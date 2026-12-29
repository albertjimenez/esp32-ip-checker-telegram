//! Persist the last reported public IP as a small file on the microSD card.
//!
//! The card is accessed through the ESP32 SDMMC host in 1-bit mode. Only short
//! FAT filenames are supported (the filesystem is built without LFN support),
//! which is why the file name lives in `.cargo/config.toml` as `SD_IP_FILE`.

use alloc::string::String;
use block_device_adapters::BufStream;
use embassy_time::{Delay, Duration, with_timeout};
use embedded_fatfs::{Error as FsError, FileSystem, FsOptions, ReadWriteSeek};
use embedded_io_async::{Read, Write};
use embedded_partitions::mbr::Scheme;
use esp_hal::{
    peripherals::{GPIO2, GPIO14, GPIO15},
    sdmmc::{SdHostController, Slot, SlotConfig},
};
use log::{error, info, warn};
use sdio::{Addressable, BlockDevice, sd::Card};

use crate::{config, public_ip::is_valid_ip};

/// Standard-speed clock; plenty for a single 30-byte file and more tolerant of
/// board routing than 40 MHz high-speed mode.
const CARD_HZ: u32 = 20_000_000;

/// Upper bound for any single SD card operation so a missing or wedged card
/// cannot keep the device awake.
pub const SD_TIMEOUT: Duration = Duration::from_secs(10);

/// SDMMC slot used by the ESP32 microSD socket (1-bit mode, GPIO14/15/2).
pub type SdSlot = Slot<'static, 1, esp_hal::Async>;

/// Initialized SD card backed by the async SDMMC slot.
pub type SdCard = BlockDevice<Card, SdSlot, Delay, 512>;

/// Initialize the card on slot 1 using the board's 1-bit microSD wiring.
pub async fn open_card(
    controller: &'static SdHostController<'static>,
    clk: GPIO14<'static>,
    cmd: GPIO15<'static>,
    data0: GPIO2<'static>,
) -> Option<SdCard> {
    let slot = match controller.slot::<1>(SlotConfig::default()) {
        Ok(slot) => slot
            .with_clk(clk)
            .with_cmd(cmd)
            .with_data0(data0)
            .into_async(),
        Err(e) => {
            error!("Failed to claim SDMMC slot: {e:?}");
            return None;
        }
    };

    match with_timeout(SD_TIMEOUT, BlockDevice::new_sd_card(slot, CARD_HZ, Delay)).await {
        Ok(Ok(card)) => {
            info!(
                "microSD card initialized ({} blocks)",
                card.card().block_count()
            );
            Some(card)
        }
        Ok(Err(e)) => {
            error!("microSD card initialization failed: {e:?}");
            None
        }
        Err(_) => {
            error!("microSD card initialization timed out");
            None
        }
    }
}

/// Read the saved IP from the card, returning `None` if the file is missing,
/// invalid, or the card cannot be read.
pub async fn read_ip(card: &mut SdCard) -> Option<String> {
    let stream = BufStream::<_, 512>::new(card);
    let scheme = match Scheme::open(stream).await {
        Ok(scheme) => scheme,
        Err(e) => {
            error!("Failed to read microSD partition table: {e:?}");
            return None;
        }
    };

    match scheme {
        Scheme::Mbr(mut mbr) => {
            let Some(index) = mbr
                .iter_used()
                .find(|(_, partition)| partition.is_fat())
                .map(|(index, _)| index)
            else {
                warn!("No FAT partition found on microSD card");
                return None;
            };
            match mbr.open_partition(index).await {
                Ok(slice) => read_file(slice).await,
                Err(e) => {
                    error!("Failed to open microSD FAT partition: {e:?}");
                    None
                }
            }
        }
        Scheme::Superfloppy(io) => read_file(io).await,
        Scheme::Unknown(_) => {
            warn!("Unrecognised filesystem on microSD card");
            None
        }
    }
}

/// Write the IP to the card, replacing any previous contents. Returns `true`
/// when the file was flushed successfully.
pub async fn write_ip(card: &mut SdCard, ip: &str) -> bool {
    let stream = BufStream::<_, 512>::new(card);
    let scheme = match Scheme::open(stream).await {
        Ok(scheme) => scheme,
        Err(e) => {
            error!("Failed to read microSD partition table: {e:?}");
            return false;
        }
    };

    match scheme {
        Scheme::Mbr(mut mbr) => {
            let Some(index) = mbr
                .iter_used()
                .find(|(_, partition)| partition.is_fat())
                .map(|(index, _)| index)
            else {
                warn!("No FAT partition found on microSD card");
                return false;
            };
            match mbr.open_partition(index).await {
                Ok(slice) => write_file(slice, ip).await,
                Err(e) => {
                    error!("Failed to open microSD FAT partition: {e:?}");
                    false
                }
            }
        }
        Scheme::Superfloppy(io) => write_file(io, ip).await,
        Scheme::Unknown(_) => {
            warn!("Unrecognised filesystem on microSD card");
            false
        }
    }
}

async fn read_file<IO: ReadWriteSeek>(io: IO) -> Option<String> {
    let fs = match FileSystem::new(io, FsOptions::new()).await {
        Ok(fs) => fs,
        Err(e) => {
            error!("Failed to mount microSD filesystem: {e:?}");
            return None;
        }
    };

    let result = {
        let root = fs.root_dir();
        match root.file_exists(config::SD_IP_FILE).await {
            Ok(false) => {
                info!("microSD file {} not found", config::SD_IP_FILE);
                None
            }
            Ok(true) => match root.open_file(config::SD_IP_FILE).await {
                Ok(mut file) => {
                    let mut buf = [0u8; 65];
                    let mut len = 0;
                    let mut read_err = None;
                    while len < buf.len() {
                        match file.read(&mut buf[len..]).await {
                            Ok(0) => break,
                            Ok(n) => len += n,
                            Err(e) => {
                                read_err = Some(e);
                                break;
                            }
                        }
                    }
                    match read_err {
                        Some(e) => {
                            error!("Failed to read microSD file: {e:?}");
                            None
                        }
                        None => match core::str::from_utf8(&buf[..len]) {
                            Ok(text) => {
                                let text =
                                    text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
                                if is_valid_ip(text) {
                                    info!("Loaded saved IP from microSD: {text}");
                                    Some(String::from(text))
                                } else {
                                    warn!("Ignoring invalid IP in microSD file: {text:?}");
                                    None
                                }
                            }
                            Err(_) => {
                                warn!("Ignoring non-UTF-8 microSD IP file");
                                None
                            }
                        },
                    }
                }
                Err(e) => {
                    error!("Failed to open microSD file: {e:?}");
                    None
                }
            },
            Err(e) => {
                error!("Failed to inspect microSD filesystem: {e:?}");
                None
            }
        }
    };

    if let Err(e) = fs.unmount().await {
        error!("Failed to unmount microSD filesystem: {e:?}");
    }
    result
}

/// Temporary file used while replacing the saved IP. It lives in the same
/// directory as `SD_IP_FILE` so the final rename is within one filesystem.
const TMP_IP_FILE: &str = "PUBLICIP.TMP";

async fn write_file<IO: ReadWriteSeek>(io: IO, ip: &str) -> bool {
    let fs = match FileSystem::new(io, FsOptions::new()).await {
        Ok(fs) => fs,
        Err(e) => {
            error!("Failed to mount microSD filesystem: {e:?}");
            return false;
        }
    };

    let write_result: Result<(), FsError<IO::Error>> = async {
        let root = fs.root_dir();

        // Write the complete new value to a temporary file first, then replace
        // the real file. A power loss while writing leaves the previous valid
        // file (or no file, which falls back to RTC) rather than a torn IP.
        if root.file_exists(TMP_IP_FILE).await? {
            root.remove(TMP_IP_FILE).await?;
        }
        {
            let mut file = root.create_file(TMP_IP_FILE).await?;
            file.write_all(ip.as_bytes()).await?;
            file.flush().await?;
        }
        if root.file_exists(config::SD_IP_FILE).await? {
            root.remove(config::SD_IP_FILE).await?;
        }
        root.rename(TMP_IP_FILE, &root, config::SD_IP_FILE).await
    }
    .await;

    let ok = write_result.is_ok();
    if let Err(e) = write_result {
        error!("Failed to write microSD file: {e:?}");
    }
    if let Err(e) = fs.unmount().await {
        error!("Failed to unmount microSD filesystem: {e:?}");
        return false;
    }
    ok
}
