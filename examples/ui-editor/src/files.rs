use {
    super::*,
    std::{fs, io::Write, path::Path},
};

#[derive(Clone, Copy)]
pub enum Pending {
    New(Format),
    Open,
    Close,
}

pub fn read(path: &Path) -> Result<(Format, String), String> {
    let source = fs::read_to_string(path).map_err(|error| error.to_string())?;
    Ok((Format::detect(path, &source)?, source))
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let destination = if path.exists() {
        path.canonicalize()?
    } else {
        path.to_owned()
    };
    let mut temporary =
        tempfile::NamedTempFile::new_in(destination.parent().unwrap_or(Path::new(".")))?;
    if let Ok(metadata) = destination.metadata() {
        temporary
            .as_file()
            .set_permissions(metadata.permissions())?;
    }
    temporary.write_all(text.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(destination)?;
    Ok(())
}

impl Editor {
    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("Untitled.{}", self.format.extension()));
        format!(
            "{}{}",
            if self.saved != self.source {
                "• "
            } else {
                ""
            },
            name
        )
    }

    pub fn ask(&mut self, action: Pending, host: &mut HostContext) {
        self.pending = Some(action);
        if self.saved == self.source {
            self.resume(host)
        }
    }

    pub fn resume(&mut self, host: &mut HostContext) {
        match self.pending.take() {
            Some(Pending::Close) => host.close(),
            Some(Pending::Open) => {
                host.pick_file(FileDialog::Open {
                    extension: String::new(),
                });
            }
            Some(Pending::New(format)) => self.load(format, format.starter(), None),
            None => (),
        }
    }

    pub fn save(&mut self, save_as: bool, host: &mut HostContext) -> Result<(), String> {
        if !save_as && let Some(path) = self.path.clone() {
            return self.save_to(path, host);
        }
        let extension = self.format.extension().to_string();
        host.pick_file(FileDialog::Save {
            suggested: self
                .path
                .as_ref()
                .and_then(|path| path.file_name()?.to_str())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Untitled.{extension}")),
            extension,
        });
        Ok(())
    }

    fn save_to(&mut self, path: PathBuf, host: &mut HostContext) -> Result<(), String> {
        if self.path.as_ref() == Some(&path) && path.exists() {
            let disk = fs::read_to_string(&path).map_err(|error| error.to_string())?;
            if disk != self.saved {
                return Err("File changed on disk. Use Save as… to keep both versions.".into());
            }
        }
        write(&path, &self.source).map_err(|error| error.to_string())?;
        self.path = Some(path);
        self.saved = self.source.clone();
        self.status = "Saved".into();
        self.resume(host);
        Ok(())
    }

    pub fn chosen(
        &mut self,
        dialog: FileDialog,
        result: Result<Option<String>, String>,
        host: &mut HostContext,
    ) -> Result<(), String> {
        let Some(path) = result? else { return Ok(()) };
        let mut path = PathBuf::from(path);
        match dialog {
            FileDialog::Open { .. } => {
                let (format, source) = read(&path)?;
                self.load(format, source, Some(path));
                Ok(())
            }
            FileDialog::Save { extension, .. } => {
                if path.extension().is_none() {
                    path.set_extension(extension);
                    if path.exists() {
                        return Err(format!(
                            "{} exists. Choose the full filename to confirm replacement.",
                            path.display()
                        ));
                    }
                }
                self.save_to(path, host)
            }
        }
    }
}
