#![no_std]

extern crate alloc;

pub mod config;
pub mod public_ip;
#[cfg(feature = "sd-card")]
pub mod sd_ip;
pub mod telegram;

/// Allocate a value in a static cell. Infallible as long as each call site is
/// executed only once. This is used for large networking buffers that would
/// otherwise live on a task stack.
#[macro_export]
macro_rules! mk_static {
    ($t:ty, $val:expr) => {{
        static STATIC_CELL: ::static_cell::StaticCell<$t> = ::static_cell::StaticCell::new();
        #[deny(unused_attributes)]
        let x = STATIC_CELL.uninit().write($val);
        x
    }};
}
