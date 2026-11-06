pub mod formats;
pub mod metadata;
pub mod core;
pub mod utils;
pub mod app;
pub mod cli;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
