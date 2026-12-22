use crate::{
    qtdesigner::{Binding, Importer},
    syntax::{Diagnostic, Document},
};

pub const PATH: &str = "src/reader.ui";
#[cfg(any(test, not(feature = "generated")))]
pub const SOURCE: &str = include_str!("reader.ui");

#[path = "../../markdown-common/declarative/xml_ports.rs"]
mod ports;

pub fn parse(file: &str, source: &str) -> Result<Document, Diagnostic> {
    let mut importer = Importer::default();
    ports::bind(|object, binding| importer.bind(object, binding));
    importer.parse(file, source)
}
