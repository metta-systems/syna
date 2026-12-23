pub const PATH: &str = "src/reader.slint";
#[cfg(any(test, not(feature = "generated")))]
pub const SOURCE: &str = include_str!("reader.slint");

#[path = "../../markdown-common/declarative/slint_ports.rs"]
mod ports;

pub use ports::parse;
