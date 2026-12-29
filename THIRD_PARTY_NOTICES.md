# Third-Party Notices

This project is licensed under the MIT + No Capture License (MITNC-1.1) (see `LICENSE`). It depends on
and vendors third-party software under the licenses listed below. This file is
a summary; the authoritative license texts are distributed by each upstream
project and remain in effect.

## Vendored code

| Component | Version / revision | License | Local notice |
| --- | --- | --- | --- |
| `reqwless` (vendored under `vendor/reqwless`) | 0.14.1, based on rev `b761705cc654e6f31bc064183e219aa09b33968a` with the embedded-tls certificate buffer raised to 8 KiB | Apache-2.0 | `vendor/reqwless/LICENSE` |

See `CONTRIBUTING.md` for how to update the vendored and pinned dependencies.

## Git dependencies

| Component | Revision | License |
| --- | --- | --- |
| `embedded-fatfs` | `518528cc111fcf65c48abbdeb80735a38eada112` | MIT |
| `embedded-partitions` | `518528cc111fcf65c48abbdeb80735a38eada112` | MIT |
| `block-device-driver` (patched) | `518528cc111fcf65c48abbdeb80735a38eada112` | MIT |
| `block-device-adapters` (patched) | `518528cc111fcf65c48abbdeb80735a38eada112` | MIT |

## Registry dependencies (direct)

| Component | License |
| --- | --- |
| `esp-hal`, `esp-rtos`, `esp-bootloader-esp-idf`, `esp-radio`, `esp-alloc`, `esp-log` | MIT OR Apache-2.0 |
| `embassy-net`, `embassy-executor`, `embassy-time` | MIT OR Apache-2.0 |
| `sdio` | MIT OR Apache-2.0 |
| `embedded-io-async` | MIT OR Apache-2.0 |
| `critical-section` | MIT OR Apache-2.0 |
| `static_cell` | MIT OR Apache-2.0 |
| `portable-atomic` | Apache-2.0 OR MIT |
| `log` | MIT OR Apache-2.0 |

Transitive dependencies are listed in `Cargo.lock`; their license terms are
available from their respective crates. The root CA certificates in `certs/`
are public trust-anchor certificates (GoDaddy Root Certificate Authority - G2
and GlobalSign Root CA) distributed for TLS verification.
