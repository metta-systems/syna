pub const PATH: &str = "src/reader.syna";
#[cfg(any(test, not(feature = "generated")))]
pub const SOURCE: &str = include_str!("reader.syna");

pub use syna_declarative::syntax::parse;
