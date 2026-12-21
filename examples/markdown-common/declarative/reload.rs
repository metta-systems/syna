use {
    super::*,
    syna::host::{
        Development,
        reload::{Outcome, Policy},
    },
    syna_declarative::{
        syntax::{Diagnostic, Document, Span},
        template::Model,
    },
};

pub(super) fn development(reader: &Reader) -> Development<Reader> {
    let mut dev = Development::new(reader.root.0, |reader: &mut Reader| &mut reader.ui);
    dev.layout(
        std::env::var_os("SYNA_READER")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(crate::frontend::PATH)
            }),
        |path, text| {
            let document = crate::frontend::parse(&path.display().to_string(), text)
                .map_err(|error| error.to_string())?;
            markup::validate(&document).map_err(|error| error.to_string())?;
            Ok(document)
        },
        Reader::apply_layout,
    );
    dev.diagnostics(|reader, message| {
        if let Some(message) = message {
            reader.view.screen.report_reload(
                &mut reader.ui,
                &Diagnostic::new(
                    "reload",
                    Span {
                        bytes: 0..0,
                        line: 1,
                        column: 1,
                    },
                    message,
                ),
            );
        }
    });
    resources::register(&mut dev, reader);
    dev
}

impl Reader {
    fn apply_layout(
        &mut self,
        document: &Document,
        accept: bool,
    ) -> Result<(Outcome, String), String> {
        let screen = &mut self.view.screen;
        if let Some(find) = &self.find {
            self.ui.world.insert(find.field, Policy::Protect).unwrap();
        }
        let report = screen
            .reload(&mut self.ui, document, &Model::default(), accept)
            .map_err(|error| error.to_string())?;
        if !report.protected.is_empty() && !accept {
            return Ok((
                Outcome::Protected,
                format!(
                    "Reset {:?}? Press F6 to apply or correct the file.",
                    report.protected
                ),
            ));
        }
        if let Some(find) = &self.find
            && !self.ui.world.contains(find.field)
        {
            self.find = screen
                .export::<syna_text_field::TextField>("find")
                .ok()
                .map(|handle| find::Find {
                    field: handle.entity,
                    pending_focus: true,
                });
        }
        Ok((
            Outcome::Applied,
            format!(
                "{} retained, moved {:?}, reset {:?}",
                report.retained,
                report.moved,
                [report.recreated, report.protected].concat()
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna::host::reload::{HotPatched, Patches, Snapshot},
    };

    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/reload_tests.rs"));
}
