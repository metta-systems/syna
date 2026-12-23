use {
    super::*,
    std::{
        fs::{self, OpenOptions},
        io::Write,
        path::Path,
    },
};

pub(super) enum Pending {
    Open,
    Close,
}

fn save(path: &str, bytes: &[u8]) -> Result<(), String> {
    // Exclusive creation also protects aliases of the original file.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("Choose a new filename. {error}"))?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error.to_string());
    }
    Ok(())
}

impl Reader {
    pub(super) fn ask(&mut self, action: Pending, host: &mut HostContext) -> Result<(), String> {
        if self.io || self.pdf().exporting() || self.pdf().editing() {
            return Err("Wait for the current operation to finish.".into());
        }
        self.pending = Some(action);
        if !self.pdf().modified() {
            self.resume(host);
        }
        Ok(())
    }

    pub(super) fn resume(&mut self, host: &mut HostContext) {
        match self.pending.take() {
            Some(Pending::Close) => host.close(),
            Some(Pending::Open) => {
                host.pick_file(FileDialog::Open {
                    extension: "pdf".into(),
                });
            }
            None => {}
        }
    }

    pub(super) fn save_dialog(&self, host: &mut HostContext) {
        let stem = Path::new(&self.title)
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("document");
        host.pick_file(FileDialog::Save {
            extension: "pdf".into(),
            suggested: format!("{stem} copy.pdf"),
        });
    }

    fn task(&mut self, host: &mut HostContext, work: impl FnOnce() -> Message + Send + 'static) {
        self.io = true;
        if self.replay.is_some() {
            self.file_result(work(), host);
        } else {
            let address = self.address.clone().unwrap();
            std::thread::spawn(move || {
                let _ = address.send(work());
            });
        }
    }

    pub(super) fn chosen(
        &mut self,
        dialog: FileDialog,
        result: Result<Option<String>, String>,
        host: &mut HostContext,
    ) -> Result<(), String> {
        let Some(path) = result? else {
            return Ok(());
        };
        match dialog {
            FileDialog::Open { .. } => {
                self.status = "Reading file…".into();
                self.task(host, move || {
                    Message::Loaded(fs::read(&path).map_err(|error| error.to_string()).and_then(
                        |bytes| {
                            // Validate before retiring the current draft.
                            syna_pdf::Document::open(bytes.clone())?;
                            Ok((path, bytes))
                        },
                    ))
                });
            }
            FileDialog::Save { .. } => {
                self.parts().0.export()?;
                self.saving = Some(path);
                self.status = "Exporting copy…".into();
            }
        }
        Ok(())
    }

    pub(super) fn write_copy(&mut self, result: Result<Vec<u8>, String>, host: &mut HostContext) {
        let path = self.saving.take().unwrap();
        self.task(host, move || {
            Message::Written(result.and_then(|bytes| save(&path, &bytes).map(|_| path)))
        });
    }

    pub(super) fn file_result(&mut self, message: Message, host: &mut HostContext) {
        self.io = false;
        match message {
            Message::Loaded(Ok((path, bytes))) => {
                self.title = path;
                host.set_title(format!("{} — Syna PDF", self.title));
                if let Err(error) = self.open(bytes) {
                    self.status = error;
                }
            }
            Message::Written(Ok(path)) => {
                self.parts().0.mark_saved();
                self.status = format!("Saved {path}");
                self.resume(host);
            }
            Message::Written(Err(error)) | Message::Loaded(Err(error)) => self.status = error,
            Message::Ready => unreachable!(),
        }
        host.request_redraw();
    }
}
