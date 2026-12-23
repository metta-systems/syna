use {
    crate::Resources,
    std::{
        collections::HashMap,
        fs,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    },
    syna_assets::decode_png,
    syna_core::Bitmap,
};

#[derive(Clone)]
pub struct Icons {
    directories: Arc<[PathBuf]>,
    fallback: fn(&str) -> Option<&'static [u8]>,
    cache: Arc<Mutex<HashMap<String, Bitmap>>>,
}

impl Resources {
    /// Clones of the returned handle share decoded icons.
    pub fn icons(&self) -> Icons {
        self.icons_with_fallback(|_| None)
    }

    /// Use application-provided PNG bytes when no installed asset decodes.
    pub fn icons_with_fallback(&self, fallback: fn(&str) -> Option<&'static [u8]>) -> Icons {
        let mut directories = Vec::new();
        for root in &self.roots {
            let mut sizes = subdirectories(&root.join("icons/Yaru"));
            // Prefer a 96-pixel raster when the theme supplies multiple resolutions.
            sizes.sort_by_key(
                |path| match path.file_name().and_then(|name| name.to_str()) {
                    Some("96x96") => 0,
                    Some("48x48@2x") => 1,
                    Some("48x48") => 2,
                    _ => 3,
                },
            );
            for size in sizes {
                directories.extend(subdirectories(&size));
            }
        }
        Icons {
            directories: directories.into(),
            cache: Default::default(),
            fallback,
        }
    }
}

fn subdirectories(root: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    entries.sort();
    entries
}

impl Icons {
    /// Resolve a Yaru PNG by its theme name, without a path or extension.
    pub fn lookup(&self, name: &str) -> Option<Bitmap> {
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        {
            return None;
        }
        if let Some(bitmap) = self.cache.lock().unwrap().get(name) {
            return Some(bitmap.clone());
        }
        let file = format!("{name}.png");
        let bitmap = self
            .directories
            .iter()
            .find_map(|dir| Resources::read_file(&dir.join(&file), |bytes| decode_png(bytes).ok()))
            .or_else(|| {
                let bytes = (self.fallback)(name)?;
                decode_png(bytes).ok()
            })?;
        self.cache
            .lock()
            .unwrap()
            .insert(name.into(), bitmap.clone());
        Some(bitmap)
    }

    /// Preserve the image slot when the theme lacks an icon.
    pub fn get(&self, name: &str) -> Bitmap {
        self.lookup(name).unwrap_or_else(|| Bitmap {
            width: 1,
            height: 1,
            pixels: Arc::from([0; 4]),
        })
    }
}
