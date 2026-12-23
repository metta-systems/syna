pub const PATH: &str = "src/reader.qml";
#[cfg(any(test, not(feature = "generated")))]
pub const SOURCE: &str = include_str!("reader.qml");

#[path = "../../markdown-common/declarative/qml_ports.rs"]
mod ports;

pub use ports::parse;
