use super::*;
// Allow a 64 KiB wrapped paragraph and the surrounding controls to coexist.
pub(super) const BUDGET: usize = 12 * 1024 * 1024;

fn font_data() -> Vec<Arc<[u8]>> {
    let stack = vec![
        dejavu::sans::regular().into(),
        dejavu::sans::bold().into(),
        dejavu::sans::oblique().into(),
        dejavu::sans::bold_oblique().into(),
        epaint_default_fonts::HACK_REGULAR.into(),
        epaint_default_fonts::NOTO_EMOJI_REGULAR.into(),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf")
            .as_slice()
            .into(),
    ];
    #[cfg(all(feature = "desktop", target_os = "linux"))]
    let stack = {
        let mut stack = stack;
        syna_host_winit::extend_system_fonts(
            &mut stack,
            &["Droid Sans Fallback", "Noto Sans CJK TC"],
            20 * 1024 * 1024,
        );
        stack
    };
    stack
}

#[cfg(any(test, feature = "live-inspector"))]
pub(crate) fn fonts() -> syna::text::Text {
    syna::text::Text::new(font_data(), BUDGET).unwrap()
}

pub(super) fn install(ui: &mut Ui) {
    let stack = &mut ui.assets.fonts;
    for (name, bytes) in [
        "regular",
        "bold",
        "oblique",
        "bold-oblique",
        "mono",
        "emoji",
        "tamil",
        "cjk",
        "cjk-secondary",
    ]
    .into_iter()
    .zip(font_data())
    {
        stack.register(name, bytes);
    }
    let prepared = stack.prepare([], BUDGET).unwrap();
    stack.install(&mut ui.layout, prepared, 1.);
}
