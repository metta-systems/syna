use crate::{
    gtkbuilder::{Binding, Importer},
    syntax::{Diagnostic, Document},
};

#[cfg(feature = "gtk3")]
pub const PATH: &str = "src/reader-gtk3.ui";
#[cfg(not(feature = "gtk3"))]
pub const PATH: &str = "src/reader-gtk4.ui";
#[cfg(all(feature = "gtk3", any(test, not(feature = "generated"))))]
pub const SOURCE: &str = include_str!("reader-gtk3.ui");
#[cfg(all(not(feature = "gtk3"), any(test, not(feature = "generated"))))]
pub const SOURCE: &str = include_str!("reader-gtk4.ui");

#[path = "../../markdown-common/declarative/xml_ports.rs"]
mod ports;

pub fn parse(file: &str, source: &str) -> Result<Document, Diagnostic> {
    let mut importer = Importer::default();
    ports::bind(|object, binding| importer.bind(object, binding));
    importer.parse(file, source)
}
