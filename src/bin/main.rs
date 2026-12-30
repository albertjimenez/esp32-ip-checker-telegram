#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![allow(
    renamed_and_removed_lints,
    reason = "nightly clippy renamed `large_stack_frames` to `large_unopt_stack_frames`; the old name works on both"
)]
#![deny(clippy::large_stack_frames)]

use alloc::format;
use embassy_executor::Spawner;
use embassy_net::{Runner, StackResources};
use embassy_time::{Duration, Timer, with_timeout};
use esp_hal::{
    clock::CpuClock,
    rng::Rng,
    rtc_cntl::{
        Rtc, RwdtStage, SocResetReason, reset_reason,
        sleep::{LowPower, RtcSleepConfig},
        wakeup_cause,
    },
    system::{Cpu, software_reset},
    time::{Duration as HalDuration, Instant as HalInstant},
    timer::timg::TimerGroup,
};
#[cfg(feature = "sd-card")]
use esp_hal::{
    peripherals::{GPIO2, GPIO14, GPIO15, SDHOST},
    sdmmc::{Config as SdConfig, SdHostController},
};
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, ControllerConfig, Interface, WifiController,
    sta::StationConfig,
};
use log::{error, info, warn};
use portable_atomic::{AtomicU8, Ordering};
use static_cell::ConstStaticCell;
#[cfg(feature = "sd-card")]
use telegram_esp32::sd_ip;
use telegram_esp32::{
    config, mk_static,
    public_ip::{self, TcpState as IpPublicTcpState},
    telegram::{TelegramClient, TlsBuffers},
};

#[panic_handler]
fn panic(panic_info: &core::panic::PanicInfo) -> ! {
    error!("{}", panic_info);
    // Recover instead of hanging forever: reset the chip so the device reboots
    // and retries on its own. This only runs on panic, so it can never affect
    // normal operation.
    software_reset()
}

extern crate alloc;

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    // generator version: 2.1.0
    // generator parameters: -o esp32 -o alloc -o unstable-hal -o embassy -o wifi -o ble-trouble -o log -o ci -o agents

    let hal_config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(hal_config);

    // Logs on UART0's default TX pin.
    esp_log::init_uart!(peripherals);

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: esp_bootloader_esp_idf::RECLAIMED_MEMORY_SIZE);
    // Heap for Wi-Fi/network buffers and TLS/allocations.
    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0);

    info!("Embassy initialized!");
    let reset = reset_reason(Cpu::ProCpu).unwrap_or(SocResetReason::ChipPowerOn);
    info!(
        "Reset reason: {reset:?}, wakeup cause: {:?}",
        wakeup_cause()
    );

    // Hardware recovery: if the executor or a driver wedges for more than 20 s,
    // the RTC watchdog resets the chip so it retries on its own.
    let rtc = Rtc::new(peripherals.RTC_TIMER);
    let mut rwdt = rtc.rwdt;
    rwdt.enable();
    rwdt.set_timeout(RwdtStage::Stage0, HalDuration::from_secs(20));
    rwdt.feed();
    spawner.spawn(watchdog(rwdt).unwrap());

    // Needed later to put the chip into deep sleep after reporting.
    let lpwr = mk_static!(LowPower<'static>, LowPower::new(peripherals.LPWR));

    let station_config = Config::Station(
        StationConfig::default()
            .with_ssid(
                config::WIFI_SSID
                    .try_into()
                    .expect("Wi-Fi SSID is too long"),
            )
            .with_authentication(AuthenticationMethodConfig::Wpa2Personal(
                config::WIFI_PASSWORD
                    .try_into()
                    .expect("Wi-Fi password is too long"),
            )),
    );

    info!("Starting Wi-Fi");
    let wifi_interface = Interface::station();
    let controller = WifiController::new(
        peripherals.WIFI,
        ControllerConfig::default().with_initial_config(station_config),
    )
    .expect("Failed to initialize Wi-Fi controller");

    let net_config = embassy_net::Config::dhcpv4(Default::default());
    let rng = Rng::new();
    let seed = (rng.random() as u64) << 32 | rng.random() as u64;

    let (stack, runner) = embassy_net::new(
        wifi_interface,
        net_config,
        mk_static!(StackResources<3>, StackResources::<3>::new()),
        seed,
    );

    spawner.spawn(connection(controller).unwrap());
    spawner.spawn(net_task(runner).unwrap());

    info!("Waiting for DHCP...");
    // Bound the DHCP wait: if the network never comes up, deep-sleep and retry
    // on the next wake instead of hanging here forever.
    match with_timeout(Duration::from_secs(30), stack.wait_config_up()).await {
        Ok(()) => {
            if let Some(v4) = stack.config_v4() {
                info!("Got local IP: {}", v4.address);
            }
        }
        Err(_) => {
            error!("DHCP timed out after 30s; entering deep sleep to retry later");
            lpwr.set_wakeup_deadline(HalInstant::now() + WAKE_INTERVAL);
            lpwr.sleep_deep(deep_sleep_config());
        }
    }

    // Run the TLS-heavy report in its own task so its large future lives in
    // task storage instead of on the main task's 8 KiB stack.
    #[cfg(feature = "sd-card")]
    spawner.spawn(
        report_ip(
            stack,
            lpwr,
            peripherals.SDHOST,
            peripherals.GPIO14,
            peripherals.GPIO15,
            peripherals.GPIO2,
        )
        .unwrap(),
    );
    #[cfg(not(feature = "sd-card"))]
    spawner.spawn(report_ip(stack, lpwr).unwrap());

    // Nothing else to do; keep the executor and network tasks alive.
    loop {
        Timer::after(Duration::from_secs(3600)).await;
    }
}

/// Deep-sleep interval between public IP checks (configurable via
/// `WAKE_INTERVAL_SECS` in `.cargo/config.toml` or the environment).
const WAKE_INTERVAL: HalDuration = HalDuration::from_secs(config::WAKE_INTERVAL_SECS);

/// Deep-sleep configuration that preserves RTC fast memory.
///
/// `RtcSleepConfig::deep()` powers down RTC fast memory by default, which
/// erases `SAVED_PUBLIC_IP` across deep sleep and makes every wake look like a
/// cold boot. Keep that memory powered so the saved IP actually survives.
fn deep_sleep_config() -> RtcSleepConfig {
    let mut cfg = RtcSleepConfig::deep();
    cfg.set_rtc_fastmem_pd_en(false);
    cfg
}

/// Last public IP reported to Telegram. Lives in RTC fast memory so it survives
/// deep sleep; it is zeroed on a cold boot.
///
/// Record layout: `[magic, len, crc8, data; SAVED_IP_LEN]`. `magic` is cleared
/// before the data is updated and written last, and `crc8` is validated on
/// load, so a power loss mid-write cannot leave a trusted torn value.
const SAVED_IP_LEN: usize = 64;
const SAVED_IP_MAGIC: u8 = 0xA5;
const SAVED_IP_MAGIC_IDX: usize = 0;
const SAVED_IP_LEN_IDX: usize = 1;
const SAVED_IP_CRC_IDX: usize = 2;
const SAVED_IP_DATA_IDX: usize = 3;
const SAVED_IP_RECORD_LEN: usize = SAVED_IP_DATA_IDX + SAVED_IP_LEN;
#[esp_hal::ram(unstable(rtc_fast, persistent))]
static SAVED_PUBLIC_IP: [AtomicU8; SAVED_IP_RECORD_LEN] =
    [const { AtomicU8::new(0) }; SAVED_IP_RECORD_LEN];

fn crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in bytes {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn load_byte(index: usize) -> u8 {
    SAVED_PUBLIC_IP[index].load(Ordering::Relaxed)
}

/// Copies the persisted IP into `buf`; returns `None` on a cold boot (empty),
/// invalid data, or a failed integrity check.
fn load_saved_ip(buf: &mut [u8; SAVED_IP_LEN]) -> Option<&str> {
    let magic = load_byte(SAVED_IP_MAGIC_IDX);
    if magic != SAVED_IP_MAGIC {
        if magic != 0 {
            warn!("Ignoring RTC saved IP with invalid header");
        }
        return None;
    }

    let len = load_byte(SAVED_IP_LEN_IDX) as usize;
    if len == 0 || len >= SAVED_IP_LEN {
        warn!("Ignoring RTC saved IP with invalid length");
        return None;
    }

    for (i, dst) in buf.iter_mut().enumerate().take(len) {
        *dst = load_byte(SAVED_IP_DATA_IDX + i);
    }
    if crc8(&buf[..len]) != load_byte(SAVED_IP_CRC_IDX) {
        warn!("Ignoring RTC saved IP with bad checksum");
        return None;
    }

    let text = core::str::from_utf8(&buf[..len]).ok()?;
    if !public_ip::is_valid_ip(text) {
        warn!("Ignoring invalid RTC saved IP");
        return None;
    }
    Some(text)
}

fn save_ip(ip: &str) {
    let bytes = ip.as_bytes();
    if bytes.len() >= SAVED_IP_LEN {
        error!("IP address too long to persist; not saving");
        return;
    }

    // Invalidate first, then write payload/length/checksum, then magic last.
    SAVED_PUBLIC_IP[SAVED_IP_MAGIC_IDX].store(0, Ordering::Relaxed);
    for (i, slot) in SAVED_PUBLIC_IP.iter().skip(SAVED_IP_DATA_IDX).enumerate() {
        slot.store(bytes.get(i).copied().unwrap_or(0), Ordering::Relaxed);
    }
    SAVED_PUBLIC_IP[SAVED_IP_LEN_IDX].store(bytes.len() as u8, Ordering::Relaxed);
    SAVED_PUBLIC_IP[SAVED_IP_CRC_IDX].store(crc8(bytes), Ordering::Relaxed);
    SAVED_PUBLIC_IP[SAVED_IP_MAGIC_IDX].store(SAVED_IP_MAGIC, Ordering::Relaxed);
}

/// Maximum attempts per network operation before giving up and deep-sleeping
/// (we simply retry on the next wake). Stops the device from burning power
/// retrying forever when the network is down.
const MAX_NETWORK_ATTEMPTS: u32 = 5;

static IP_TCP_STATE: ConstStaticCell<IpPublicTcpState> =
    ConstStaticCell::new(IpPublicTcpState::new());

/// Persist the IP to the microSD card if the card was initialized. Failures
/// are logged but do not prevent RTC persistence or deep sleep.
#[cfg(feature = "sd-card")]
async fn save_ip_to_sd(sd_card: &mut Option<sd_ip::SdCard>, ip: &str) {
    let Some(card) = sd_card.as_mut() else {
        return;
    };
    match with_timeout(sd_ip::SD_TIMEOUT, sd_ip::write_ip(card, ip)).await {
        Ok(true) => info!("Saved public IP to microSD ({})", config::SD_IP_FILE),
        Ok(false) => error!("Failed to save public IP to microSD"),
        Err(_) => error!("Writing public IP to microSD timed out"),
    }
}

/// Report the public IP on boot or when it changes, then enter deep sleep.
///
/// The real state machine is boxed on the heap: embassy task storage lives in
/// `.bss`, and keeping this large future there shrinks the main stack (which
/// is the memory left after `.bss`) until the TLS handshake overflows it.
#[embassy_executor::task]
async fn report_ip(
    stack: embassy_net::Stack<'static>,
    lpwr: &'static mut LowPower<'static>,
    #[cfg(feature = "sd-card")] sdhost: SDHOST<'static>,
    #[cfg(feature = "sd-card")] sd_clk: GPIO14<'static>,
    #[cfg(feature = "sd-card")] sd_cmd: GPIO15<'static>,
    #[cfg(feature = "sd-card")] sd_data0: GPIO2<'static>,
) {
    #[cfg(feature = "sd-card")]
    let inner = report_ip_inner(stack, lpwr, sdhost, sd_clk, sd_cmd, sd_data0);
    #[cfg(not(feature = "sd-card"))]
    let inner = report_ip_inner(stack, lpwr);
    alloc::boxed::Box::pin(inner).await;
}

#[allow(
    clippy::large_stack_frames,
    reason = "the task future is boxed on the heap; the poll frame depth is driven by TLS"
)]
async fn report_ip_inner(
    stack: embassy_net::Stack<'static>,
    lpwr: &'static mut LowPower<'static>,
    #[cfg(feature = "sd-card")] sdhost: SDHOST<'static>,
    #[cfg(feature = "sd-card")] sd_clk: GPIO14<'static>,
    #[cfg(feature = "sd-card")] sd_cmd: GPIO15<'static>,
    #[cfg(feature = "sd-card")] sd_data0: GPIO2<'static>,
) {
    let ip_tcp_state = IP_TCP_STATE.take();
    let mut tls_buffers = TlsBuffers::take();

    // The microSD card is optional and only compiled in with the `sd-card`
    // feature. If it is missing or fails, fall back to the RTC-persisted IP.
    #[cfg(feature = "sd-card")]
    let mut sd_card = {
        info!("Initializing microSD card...");
        match SdHostController::new(sdhost, SdConfig::default()) {
            Ok(controller) => {
                let controller: &'static SdHostController<'static> =
                    &*mk_static!(SdHostController<'static>, controller);
                sd_ip::open_card(controller, sd_clk, sd_cmd, sd_data0).await
            }
            Err(e) => {
                error!("Failed to initialize SDMMC controller: {e:?}");
                None
            }
        }
    };

    // The card is the source of truth across power cycles; RTC memory is the
    // fallback when it is absent or unreadable.
    #[cfg(feature = "sd-card")]
    let sd_saved = match sd_card.as_mut() {
        Some(card) => match with_timeout(sd_ip::SD_TIMEOUT, sd_ip::read_ip(card)).await {
            Ok(ip) => ip,
            Err(_) => {
                error!("Reading microSD card timed out");
                None
            }
        },
        None => None,
    };

    // Fetch the current public IP, retrying a bounded number of times.
    let mut ip = None;
    for attempt in 1..=MAX_NETWORK_ATTEMPTS {
        info!("Fetching public IP (attempt {attempt})...");
        match public_ip::fetch(stack, ip_tcp_state, &mut tls_buffers).await {
            Ok(found) => {
                ip = Some(found);
                break;
            }
            Err(e) => {
                error!("Failed to fetch public IP: {e:?}");
                if attempt < MAX_NETWORK_ATTEMPTS {
                    Timer::after(Duration::from_secs(10)).await;
                }
            }
        }
    }

    let Some(ip) = ip else {
        error!("Could not fetch the public IP; retrying after deep sleep");
        lpwr.set_wakeup_deadline(HalInstant::now() + WAKE_INTERVAL);
        lpwr.sleep_deep(deep_sleep_config());
    };

    info!("Public IP: {ip}");
    let mut saved_buf = [0u8; SAVED_IP_LEN];
    let rtc_saved = load_saved_ip(&mut saved_buf);
    let rtc_matches = rtc_saved == Some(ip.as_str());
    #[cfg(feature = "sd-card")]
    let sd_matches = sd_saved.as_deref() == Some(ip.as_str());
    #[cfg(not(feature = "sd-card"))]
    let sd_matches = false;

    // If either store already knows this IP, suppress the notification. This
    // also prevents duplicate alerts when one store failed to update on an
    // earlier wake (for example a missing or write-protected microSD card).
    if rtc_matches || sd_matches {
        if rtc_saved != Some(ip.as_str()) {
            info!("RTC IP out of date; updating from microSD/current IP");
        }
        #[cfg(feature = "sd-card")]
        if sd_saved.as_deref() != Some(ip.as_str()) {
            info!("microSD IP out of date; updating to current IP");
        }
        info!("Public IP unchanged ({ip}); skipping Telegram");
        // Keep both stores in sync, e.g. create the microSD file on the first
        // boot where it is missing even if the IP itself has not changed.
        if !rtc_matches {
            save_ip(&ip);
        }
        #[cfg(feature = "sd-card")]
        if !sd_matches && sd_card.is_some() {
            save_ip_to_sd(&mut sd_card, &ip).await;
        }
    } else {
        #[cfg(feature = "sd-card")]
        let previous = match (sd_saved.as_deref(), rtc_saved) {
            (Some(sd), Some(rtc)) if sd != rtc => {
                warn!("microSD IP {sd} differs from RTC IP {rtc}; using microSD");
                Some(sd)
            }
            (Some(sd), _) => Some(sd),
            (None, rtc) => rtc,
        };
        #[cfg(not(feature = "sd-card"))]
        let previous = rtc_saved;
        let message = match previous {
            Some(old) => format!("ESP32 public IP changed: {old} -> {ip}"),
            None => format!("ESP32 powered on. Public IP: {ip}"),
        };

        // Send the message, retrying a bounded number of times. Reuse the
        // same TLS buffers that were used for the public-IP lookup.
        let mut telegram = TelegramClient::new(stack, tls_buffers);
        let mut sent = false;
        for attempt in 1..=MAX_NETWORK_ATTEMPTS {
            match telegram.send_message(&message).await {
                Ok(()) => {
                    sent = true;
                    break;
                }
                Err(e) => {
                    error!("Failed to send Telegram message: {e:?}");
                    if attempt < MAX_NETWORK_ATTEMPTS {
                        Timer::after(Duration::from_secs(10)).await;
                    }
                }
            }
        }

        if sent {
            save_ip(&ip);
            #[cfg(feature = "sd-card")]
            save_ip_to_sd(&mut sd_card, &ip).await;
            info!("Public IP reported to Telegram");
        } else {
            error!("Could not reach Telegram; retrying after deep sleep");
        }
    }

    info!("Entering deep sleep for {}s", config::WAKE_INTERVAL_SECS);
    lpwr.set_wakeup_deadline(HalInstant::now() + WAKE_INTERVAL);
    lpwr.sleep_deep(deep_sleep_config());
}

#[embassy_executor::task]
async fn watchdog(mut rwdt: esp_hal::rtc_cntl::Rwdt) {
    loop {
        rwdt.feed();
        Timer::after(Duration::from_secs(5)).await;
    }
}

#[allow(
    clippy::large_stack_frames,
    reason = "task future lives in static task storage; the poll frame is ~1.2 KiB"
)]
#[embassy_executor::task]
async fn connection(mut controller: WifiController<'static>) {
    info!("Wi-Fi connection task started");

    loop {
        info!("Connecting to Wi-Fi '{:?}'...", config::WIFI_SSID);
        match with_timeout(Duration::from_secs(15), controller.connect_async()).await {
            Ok(Ok(info)) => {
                info!("Wi-Fi connected: {info:?}");
                let info = controller.wait_for_disconnect_async().await.ok();
                info!("Wi-Fi disconnected: {info:?}");
            }
            Ok(Err(e)) => error!("Failed to connect to Wi-Fi: {e:?}"),
            Err(_) => error!("Wi-Fi connect timed out"),
        }

        Timer::after(Duration::from_secs(5)).await;
    }
}

#[embassy_executor::task]
async fn net_task(mut runner: Runner<'static, Interface>) {
    runner.run().await
}
