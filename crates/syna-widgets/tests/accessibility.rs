use {
    syna_a11y::{ScreenReader, Window},
    syna_widgets::Ui,
};

#[test]
fn overrides_are_local_and_clearing_restores_the_latest_host_value() {
    let mut ui = Ui::default();
    let other = Ui::default();
    let mut tree = Window::default();
    ui.column().button(&mut ui, "Save");
    ui.accessibility(&mut tree, "Test", []);
    assert_eq!(
        ui.accessibility_preferences().screen_reader,
        ScreenReader::Unknown
    );
    let initial = tree.nodes.clone();
    ui.system_accessibility.screen_reader = ScreenReader::Inactive;
    ui.set_screen_reader_override(Some(ScreenReader::Active));
    assert!(ui.accessibility_preferences().screen_reader.is_active());
    assert_eq!(
        other.accessibility_preferences().screen_reader,
        ScreenReader::Unknown
    );
    ui.set_screen_reader_override(Some(ScreenReader::Unknown));
    ui.system_accessibility.screen_reader = ScreenReader::Active;
    assert_eq!(
        ui.accessibility_preferences().screen_reader,
        ScreenReader::Unknown
    );
    ui.set_screen_reader_override(None);
    assert!(ui.accessibility_preferences().screen_reader.is_active());
    ui.accessibility(&mut tree, "Test", []);
    assert_eq!(tree.nodes, initial);
    ui.system_accessibility.screen_reader = ScreenReader::Inactive;
    assert_eq!(
        ui.accessibility_preferences().screen_reader,
        ScreenReader::Inactive
    );
}
