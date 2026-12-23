//! XDG data directories may point at content snaps. Keep host paths out of screens.
use {
    std::{env, fs, path::PathBuf, sync::Arc},
    syna_text::Text,
    syna_theme::Colors,
    syna_widgets::Ui,
};

#[derive(Default)]
pub struct Resources {
    pub(super) roots: Vec<PathBuf>,
}

impl Resources {
    /// Search data roots in priority order, then use the bundled resources.
    pub fn from_roots(roots: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            roots: roots.into_iter().collect(),
        }
    }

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
            names
                .iter()
                .find_map(|name| Self::read_file(&root.join(name), &parse))
        })
    }

    pub(super) fn read_file<T>(
        path: &std::path::Path,
        parse: impl Fn(&[u8]) -> Option<T>,
    ) -> Option<T> {
        if fs::metadata(path).ok()?.len() > 16 * 1024 * 1024 {
            return None;
        }
        parse(&fs::read(path).ok()?)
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
                    Some("theme_selected_bg_color" | "accent_bg_color") => {
                        colors.accent = value;
                        colors.control = value;
                        colors.focus = value;
                    }
                    Some("theme_bg_color" | "window_bg_color") => colors.surface = value,
                    Some("theme_fg_color" | "window_fg_color") => colors.text = value,
                    Some("theme_base_color" | "view_bg_color") => colors.panel = value,
                    _ => {}
                }
            }
        }
        colors
    }

    /// Install colors and typography without loading icons or requiring an adapter.
    pub fn install_theme(&self, ui: &mut Ui, fallback: Arc<[u8]>) -> Colors {
        let colors = self.colors();
        colors.apply(&mut ui.world).unwrap();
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
        colors
    }

    #[cfg(feature = "icons")]
    pub fn install(&self, ui: &mut Ui, fallback: Arc<[u8]>) -> crate::Icons {
        self.install_theme(ui, fallback);
        self.icons()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_install_uses_individual_overrides_and_bundled_font() {
        let root = env::temp_dir().join(format!("syna-yaru-{}", std::process::id()));
        let theme = root.join("themes/Yaru/gtk-3.0");

        fs::create_dir_all(&theme).unwrap();

        fs::write(
            theme.join("gtk.css"),
            "@define-color theme_bg_color #123456; @define-color theme_fg_color @other;",
        )
        .unwrap();
        let resources = Resources {
            roots: vec![root.clone()],
        };
        assert_eq!(resources.colors().surface, 0x123456ff);
        assert_eq!(resources.colors().text, super::super::LIGHT.text);
        let mut ui = Ui::default();
        let colors = resources.install_theme(
            &mut ui,
            Arc::from(include_bytes!("../assets/Ubuntu-Regular.ttf").as_slice()),
        );
        let owner = ui.world.spawn();
        assert_eq!(Colors::resolve(&ui.world, owner), colors);
        fs::remove_dir_all(root).unwrap();
    }
}
