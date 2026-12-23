use {
    crate::Resources,
    std::{
        fs,
        path::{Path, PathBuf},
        sync::Arc,
    },
    syna_core::Bitmap,
};
#[cfg(feature = "icons")]
use {
    std::{collections::HashMap, sync::Mutex},
    syna_assets::decode_png,
};

#[cfg(feature = "icons")]
#[derive(Clone)]
pub struct Icons {
    directories: Arc<[PathBuf]>,
    fallback: fn(&str) -> Option<&'static [u8]>,
    cache: Arc<Mutex<HashMap<String, Bitmap>>>,
}

#[cfg(feature = "icons")]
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

#[cfg(feature = "icons")]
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

#[cfg(feature = "svg")]
impl Resources {
    /// Resolve symbolic SVGs from the installed theme or a bundled fallback.
    /// The caller supplies theme names without the -symbolic.svg suffix.
    pub fn symbolic_icons(
        &self,
        fallback: fn(&str) -> Option<&'static [u8]>,
    ) -> impl FnMut(&str, u16, u32) -> Option<Bitmap> + use<> {
        let directories: Vec<_> = self
            .roots
            .iter()
            .flat_map(|root| {
                let theme = root.join("icons/Yaru");
                ["scalable", "symbolic", "16x16"]
                    .into_iter()
                    .flat_map(move |size| subdirectories(&theme.join(size)))
            })
            .collect();
        let mut cache = syna_assets::BitmapCache::new(2 * 1024 * 1024);
        move |name, pixels, color| {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return None;
            }
            let key = (name.to_owned(), pixels, color);
            if let Some(bitmap) = cache.get(&key) {
                return Some(bitmap.clone());
            }
            let decode = |bytes: &[u8]| syna_assets::decode_svg_icon(bytes, pixels).ok();
            let file = format!("{name}-symbolic.svg");
            let mut bitmap = directories
                .iter()
                .find_map(|dir| Self::read_file(&dir.join(&file), decode))
                .or_else(|| decode(fallback(name)?))?;
            let [red, green, blue, alpha] = color.to_be_bytes();
            for pixel in Arc::make_mut(&mut bitmap.pixels).as_chunks_mut::<4>().0 {
                let coverage = (u16::from(pixel[3]) * u16::from(alpha) + 127) / 255;
                *pixel = [red, green, blue, coverage as u8];
            }
            let _ = cache.insert(key, bitmap.clone());
            Some(bitmap)
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn symbolic_icons_prefer_yaru_and_cache_by_color_and_size() {
    let root = std::env::temp_dir().join(format!("syna-icons-{}", std::process::id()));
    let theme = root.join("icons/Yaru/scalable/actions");
    fs::create_dir_all(&theme).unwrap();
    let file = theme.join("go-next-symbolic.svg");
    fs::write(&file, br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4"/></svg>"#).unwrap();
    let mut resolve = Resources::from_roots([root.clone()]).symbolic_icons(|_|Some(br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="2" height="4"/></svg>"#));
    let installed = resolve("go-next", 4, 0x112233ff).unwrap();
    assert_eq!(&installed.pixels[12..16], &[17, 34, 51, 255]);
    assert_eq!(
        &resolve("go-next", 4, 0xffffff80).unwrap().pixels[12..16],
        &[255, 255, 255, 128]
    );
    fs::write(file, b"invalid").unwrap();
    assert!(Arc::ptr_eq(
        &installed.pixels,
        &resolve("go-next", 4, 0x112233ff).unwrap().pixels
    ));
    let fallback = resolve("go-next", 8, 0x112233ff).unwrap();
    assert_eq!(fallback.width, 8);
    assert_eq!(fallback.pixels[31], 0);
    assert!(resolve("../escape", 4, 0xff).is_none());
    fs::remove_dir_all(root).unwrap();
}
