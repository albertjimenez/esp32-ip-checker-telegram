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
use embassy_time::{Duration, Timer};
use esp_hal::{
    clock::CpuClock,
    rng::Rng,
    rtc_cntl::{
        SocResetReason,
        reset_reason,
        sleep::{LowPower, RtcSleepConfig},
        wakeup_cause,
    },
    system::Cpu,
    time::{Duration as HalDuration, Instant as HalInstant},
    timer::timg::TimerGroup,
};
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, ControllerConfig, Interface, WifiController,
    sta::StationConfig,
};
use log::{error, info};
use telegram_esp32::{
    config, mk_static,
    public_ip::{self, TcpState as IpPublicTcpState},
    telegram::TelegramClient,
};

#[panic_handler]
fn panic(panic_info: &core::panic::PanicInfo) -> ! {
    error!("{}", panic_info);
    loop {}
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
    info!("Reset reason: {reset:?}, wakeup cause: {:?}", wakeup_cause());

    // Needed later to put the chip into deep sleep after reporting.
    let lpwr = mk_static!(LowPower<'static>, LowPower::new(peripherals.LPWR));

    let station_config = Config::Station(
        StationConfig::default()
            .with_ssid(config::WIFI_SSID.try_into().expect("Wi-Fi SSID is too long"))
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
    stack.wait_config_up().await;
    if let Some(v4) = stack.config_v4() {
        info!("Got local IP: {}", v4.address);
    }

    // Run the TLS-heavy report in its own task so its large future lives in
    // task storage instead of on the main task's 8 KiB stack.
    spawner.spawn(report_ip(stack, lpwr).unwrap());

    // Nothing else to do; keep the executor and network tasks alive.
    loop {
        Timer::after(Duration::from_secs(3600)).await;
    }
}

/// Wake up periodically to refresh the public IP report. Set to 24 hours.
const WAKE_INTERVAL: HalDuration = HalDuration::from_secs(24 * 60 * 60);

/// Power-on report: fetch the public IP and send it to Telegram, retrying
/// until both steps succeed, then enter deep sleep.
#[embassy_executor::task]
async fn report_ip(
    stack: embassy_net::Stack<'static>,
    lpwr: &'static mut LowPower<'static>,
) {
    let telegram = mk_static!(TelegramClient, TelegramClient::new(stack));
    let ip_tcp_state = mk_static!(IpPublicTcpState, IpPublicTcpState::new());

    let mut attempt = 0u32;
    loop {
        attempt += 1;
        info!("Fetching public IP (attempt {attempt})...");

        match public_ip::fetch(stack, ip_tcp_state).await {
            Ok(ip) => {
                info!("Public IP: {ip}");
                let message = format!("ESP32 powered on. Public IP: {ip}");
                match telegram.send_message(&message).await {
                    Ok(()) => {
                        info!("Public IP reported to Telegram; entering deep sleep");
                        lpwr.set_wakeup_deadline(HalInstant::now() + WAKE_INTERVAL);
                        lpwr.sleep_deep(RtcSleepConfig::deep());
                    }
                    Err(e) => error!("Failed to send Telegram message: {e:?}"),
                }
            }
            Err(e) => error!("Failed to fetch public IP: {e:?}"),
        }

        Timer::after(Duration::from_secs(10)).await;
    }
}

#[embassy_executor::task]
async fn connection(mut controller: WifiController<'static>) {
    info!("Wi-Fi connection task started");

    loop {
        info!("Connecting to Wi-Fi '{:?}'...", config::WIFI_SSID);
        match controller.connect_async().await {
            Ok(info) => {
                info!("Wi-Fi connected: {info:?}");
                let info = controller.wait_for_disconnect_async().await.ok();
                info!("Wi-Fi disconnected: {info:?}");
            }
            Err(e) => error!("Failed to connect to Wi-Fi: {e:?}"),
        }

        Timer::after(Duration::from_secs(5)).await;
    }
}

#[embassy_executor::task]
async fn net_task(mut runner: Runner<'static, Interface>) {
    runner.run().await
}
