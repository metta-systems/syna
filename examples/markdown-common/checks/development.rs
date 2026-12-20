//! Shared resource locations and locale policy for the two Markdown readers.
use super::*;
use std::path::Path;
use syna::host::Development;

pub(super) fn register(dev: &mut Development<Reader>, reader: &Reader) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"));
    #[cfg(feature = "dev")]
    dev.rust(
        directory
            .parent()
            .unwrap()
            .join("markdown-common/src/behavior.rs"),
        behavior::PATCH,
        checkpoint::save,
        checkpoint::restore,
    );
    dev.styles(
        std::env::var_os("SYNA_STYLE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| directory.join("src/reader.scss")),
    );
    let locales = directory.parent().unwrap().join("markdown-common/locales");
    dev.catalogs(
        LANGUAGES.map(|(locale, _)| (locale, locales.join(format!("{locale}.ftl")))),
        markdown_common::KEYS,
        |reader, catalogs| {
            reader.catalogs = catalogs;
            reader.set_language(reader.language);
            reader.title_state = None;
        },
    );
    let fonts = &reader.ui.assets.fonts;
    let path = directory
        .parent()
        .unwrap()
        .join("common/fonts/DejaVuSans.ttf");
    dev.fonts(
        fonts,
        [(fonts.get("regular").unwrap(), path)],
        reader_fonts::BUDGET,
        1.,
    );
}

#[cfg(feature = "dev")]
#[path = "development/checkpoint.rs"]
mod checkpoint;
