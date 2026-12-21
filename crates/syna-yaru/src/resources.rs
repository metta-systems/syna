//! XDG data directories may point at content snaps. Keep host paths out of screens.
use {
    std::{collections::HashMap, env, fs, path::PathBuf, sync::Arc},
    syna::{Colors, Ui, assets::decode_png, core::Bitmap, text::Text},
};

#[derive(Default)]
pub struct Resources {
    roots: Vec<PathBuf>,
}

impl Resources {
    pub fn installed() -> Self {
        let mut roots = Vec::new();
        if let Some(value) = env::var_os("XDG_DATA_HOME") {
            roots.push(value.into())
        }
        if let Some(value) = env::var_os("SNAP") {
            let snap = PathBuf::from(value);
            roots.extend(
                ["data-dir", "usr/share", "gnome-platform/usr/share"].map(|dir| snap.join(dir)),
            );
        }
        if let Some(value) = env::var_os("XDG_DATA_DIRS") {
            roots.extend(env::split_paths(&value).filter(|dir| dir.is_absolute()))
        }
        roots.extend(["/usr/local/share".into(), "/usr/share".into()]);
        Self { roots }
    }

    fn read<T>(&self, names: &[&str], parse: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        self.roots.iter().find_map(|root| {
            names.iter().find_map(|name| {
                let path = root.join(name);
                if fs::metadata(&path).ok()?.len() > 16 * 1024 * 1024 {
                    return None;
                }
                parse(&fs::read(path).ok()?)
            })
        })
    }

    pub fn colors(&self) -> Colors {
        let mut colors = super::LIGHT;
        if let Some(css) = self.read(
            &["themes/Yaru/gtk-3.0/gtk.css", "themes/Yaru/gtk-4.0/gtk.css"],
            |bytes| String::from_utf8(bytes.into()).ok(),
        ) {
            for declaration in css.split(';') {
                let Some((_, definition)) = declaration.rsplit_once("@define-color") else {
                    continue;
                };
                let mut words = definition.split_whitespace();
                let name = words.next();
                let Some(hex) = words
                    .next()
                    .and_then(|value| value.strip_prefix('#'))
                    .filter(|hex| hex.len() == 6)
                else {
                    continue;
                };
                let Ok(rgb) = u32::from_str_radix(hex, 16) else {
                    continue;
                };
                let value = rgb << 8 | 255;
                match name {
                    Some("theme_selected_bg_color" | "accent_bg_color") => colors.accent = value,
                    Some("theme_bg_color" | "window_bg_color") => colors.surface = value,
                    Some("theme_fg_color" | "window_fg_color") => colors.text = value,
                    Some("theme_base_color" | "view_bg_color") => colors.panel = value,
                    _ => {}
                }
            }
        }
        colors
    }

    pub fn install(&self, ui: &mut Ui, fallback: Arc<[u8]>) -> Icons {
        self.colors().apply(&mut ui.world).unwrap();
        let fonts =
            |bytes: &[u8]| Text::new([Arc::from(bytes), fallback.clone()], 4 * 1024 * 1024).ok();
        let text = self
            .read(
                &[
                    "fonts/truetype/ubuntu/Ubuntu-R.ttf",
                    "fonts/truetype/ubuntu/Ubuntu-Regular.ttf",
                    "fonts/truetype/ubuntu/UbuntuSans[wdth,wght].ttf",
                ],
                fonts,
            )
            .or_else(|| fonts(include_bytes!("../assets/Ubuntu-Regular.ttf")))
            .unwrap();
        ui.layout.set_text(text, 1.);
        let mut icons = HashMap::new();
        macro_rules! load {
            ($($name:literal),*) => {
                $(
                    let paths = [
                        concat!("icons/Yaru/96x96/apps/", $name, ".png"),
                        concat!("icons/Yaru/48x48@2x/apps/", $name, ".png"),
                        concat!("icons/Yaru/48x48/apps/", $name, ".png"),
                    ];
                    let bitmap = self.read(&paths, |bytes| decode_png(bytes).ok())
                        .unwrap_or_else(|| {
                            decode_png(include_bytes!(concat!("../assets/", $name, ".png")))
                                .expect(concat!("invalid bundled Yaru icon ", $name))
                        });
                    icons.insert($name, bitmap);
                )*
            };
        }
        load!(
            "webbrowser-app",
            "libreoffice-main",
            "clock-app",
            "music-app",
            "calendar-app",
            "camera-app",
            "games-app",
            "gallery-app",
            "weather-app",
            "mail-app",
            "terminal-app",
            "app-center",
            "applications-development-symbolic",
            "applications-games-symbolic",
            "applications-office-symbolic",
            "edit-find-symbolic",
            "explore-symbolic",
            "go-previous-symbolic",
            "help-about-symbolic",
            "non-starred-symbolic",
            "view-list-symbolic"
        );
        Icons(Arc::new(icons))
    }
}

#[derive(Clone)]
pub struct Icons(Arc<HashMap<&'static str, Bitmap>>);

impl Icons {
    pub fn get(&self, name: &str) -> Bitmap {
        self.0.get(name).unwrap_or(&self.0["app-center"]).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_roots_override_individual_theme_colors_and_fallback_per_asset() {
        let root = env::temp_dir().join(format!("syna-yaru-{}", std::process::id()));
        let theme = root.join("themes/Yaru/gtk-3.0");
        let icons = root.join("icons/Yaru/48x48/apps");
        fs::create_dir_all(&theme).unwrap();
        fs::create_dir_all(&icons).unwrap();
        fs::write(
            theme.join("gtk.css"),
            "@define-color theme_bg_color #123456; @define-color theme_fg_color @other;",
        )
        .unwrap();
        fs::write(
            icons.join("music-app.png"),
            include_bytes!("../assets/calendar-app.png"),
        )
        .unwrap();
        fs::write(icons.join("games-app.png"), b"broken").unwrap();
        let resources = Resources {
            roots: vec![root.clone()],
        };
        assert_eq!(resources.colors().surface, 0x123456ff);
        assert_eq!(resources.colors().text, super::super::LIGHT.text);
        let mut ui = Ui::default();
        let icons = resources.install(
            &mut ui,
            Arc::from(include_bytes!("../assets/Ubuntu-Regular.ttf").as_slice()),
        );
        assert_eq!(
            icons.get("music-app").pixels,
            icons.get("calendar-app").pixels
        );
        assert_eq!(icons.get("games-app").width, 96);
        fs::remove_dir_all(root).unwrap();
    }
}
