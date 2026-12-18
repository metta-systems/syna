#![cfg(feature = "fluent")]
use syna_l10n::{Catalog, tr};

#[test]
fn context_is_identity_and_notes_are_independent() {
    let keys = [
        ("Open", Some("action"), "open-file"),
        ("Open", Some("state"), "open-state"),
    ];
    let catalog = Catalog::new(
        "es",
        "-app = Syna\nopen-file = Abrir\n    .tooltip = { -app }\nopen-state = Abierta",
        &keys,
    )
    .unwrap();
    let action = tr!("Open";context="action");
    assert_eq!(catalog.format(&action).unwrap(), "Abrir");
    assert_eq!(
        catalog.lookup(&action, Some("tooltip")).unwrap().unwrap(),
        "Syna"
    );
    assert_eq!(
        catalog.format(&tr!("Open";context="state")).unwrap(),
        "Abierta"
    );
    assert_eq!(catalog.format(&tr!("Open")).unwrap(), "Open");
    assert!(Catalog::new("es", "", &[keys[0], keys[0]]).is_err());
    assert!(Catalog::new("es", "bad = {", &keys).is_err());
}

#[test]
fn translation_can_select_on_an_argument_absent_from_english() {
    let name = String::from("Mira");
    let catalog = Catalog::new(
        "he",
        r#"joined = { $gender ->
    [female] { $name } הצטרפה
   *[other] { $name } הצטרף
}"#,
        &[("{name} joined.", None, "joined")],
    )
    .unwrap();
    for (gender, verb) in [("female", "הצטרפה"), ("male", "הצטרף")] {
        let message = tr!("{name} joined.", gender);
        assert_eq!(
            catalog.format(&message).unwrap(),
            format!("\u{2068}{name}\u{2069} {verb}")
        );
    }
    assert!(catalog.format(&tr!("{name} joined.")).is_err());
    assert_eq!(
        tr!("{{{name}}}").english().unwrap(),
        "{\u{2068}Mira\u{2069}}"
    );
}

#[test]
fn arabic_selects_all_six_forms_and_spanish_formats_after_selection() {
    let keys = [("{count} messages", None, "inbox")];
    let arabic = Catalog::new(
        "ar",
        r#"inbox = { $count ->
    [zero] zero
    [one] one
    [two] two
    [few] few
    [many] many
   *[other] other
}"#,
        &keys,
    )
    .unwrap();
    for (count, expected) in [
        (0, "zero"),
        (1, "one"),
        (2, "two"),
        (3, "few"),
        (11, "many"),
        (100, "other"),
    ] {
        let message = tr!("{count} messages");
        assert_eq!(arabic.format(&message).unwrap(), expected);
    }
    let spanish = Catalog::new("es", "inbox = { $count } mensajes", &keys).unwrap();
    assert_eq!(
        spanish
            .format(&tr!("{count} messages", count = 12345))
            .unwrap(),
        "\u{2068}12.345\u{2069} mensajes"
    );
}

#[test]
#[cfg(feature = "mo")]
fn compiled_and_static_catalogs_preserve_terms_attributes_and_selectors() {
    let keys = &[("{count} messages", None, "inbox")];
    let packed = include_bytes!("data/es.mo");
    let table = syna_l10n::Table {
        keys,
        entries: include!("data/es.rs"),
    };
    let catalogs = [
        Catalog::from_mo("es", packed, keys).unwrap(),
        Catalog::from_table("es", table).unwrap(),
        Catalog::new("es", include_str!("data/es.ftl"), keys).unwrap(),
    ];
    for catalog in catalogs {
        let message = tr!("{count} messages",count=2;one="One");
        assert_eq!(
            catalog.format(&message).unwrap(),
            "\u{2068}2\u{2069} mensajes"
        );
        assert_eq!(
            catalog.lookup(&message, Some("tooltip")).unwrap().unwrap(),
            "Syna"
        );
        assert_eq!(
            catalog
                .format(&tr!("{count} messages",count=1;one="One"))
                .unwrap(),
            "Un mensaje"
        );
    }
    for end in 0..packed.len() {
        assert!(Catalog::from_mo("es", &packed[..end], keys).is_err());
    }
}

#[test]
fn an_explicit_equal_translation_stops_the_fallback_chain() {
    let keys = [("Save", None, "save"), ("Open", None, "open")];
    let spanish = Catalog::new("es", "save = Guardar\nopen = Abrir", &keys).unwrap();
    let local = Catalog::new("es-MX", "save = Save", &keys)
        .unwrap()
        .with_fallback(spanish.into());
    assert_eq!(local.format(&tr!("Save")).unwrap(), "Save");
    assert_eq!(local.format(&tr!("Open")).unwrap(), "Abrir");
    assert_eq!(local.format(&tr!("Unknown")).unwrap(), "Unknown");
}

#[test]
fn raw_source_supports_nested_selectors_and_named_attributes() {
    let count = 1;
    let message = tr!(fluent r#"{ $role ->
        [reader] { $count ->
            [one] One reader
           *[other] Many readers
        }
       *[other] Editor
    }
    .tooltip = Read only"#,role="reader",count;context="audience");
    assert_eq!(message.english().unwrap(), "One reader");
    let keys = [(message.source, message.context, "audience")];
    let english = Catalog::new("en", &format!("audience = {}", message.pattern), &keys).unwrap();
    assert_eq!(
        english.lookup(&message, Some("tooltip")).unwrap().unwrap(),
        "Read only"
    );
}

#[test]
fn rtl_sentence_isolates_a_latin_filename() {
    let filename = "report-2026.md";
    let catalog = Catalog::new(
        "ar",
        "saved = تم حفظ { $filename } بنجاح.",
        &[("Saved {filename}", None, "saved")],
    )
    .unwrap();
    assert!(catalog.is_rtl());
    assert_eq!(
        catalog.format(&tr!("Saved {filename}")).unwrap(),
        "تم حفظ \u{2068}report-2026.md\u{2069} بنجاح."
    );
}

#[test]
fn edited_source_requires_migrating_translations_and_fluent_references() {
    let keys = [("Save document", None, "new-save"), ("Hint", None, "hint")];
    let stale = Catalog::new("es", "old-save = Guardar\nhint = Pulse { old-save }", &keys).unwrap();
    assert_eq!(
        stale.format(&tr!("Save document")).unwrap(),
        "Save document"
    );
    let broken = Catalog::new(
        "es",
        "new-save = Guardar documento\nhint = Pulse { old-save }",
        &keys,
    )
    .unwrap();
    assert!(broken.format(&tr!("Hint")).is_err());
    let migrated = Catalog::new(
        "es",
        "new-save = Guardar documento\nhint = Pulse { new-save }",
        &keys,
    )
    .unwrap();
    assert!(
        migrated
            .format(&tr!("Hint"))
            .unwrap()
            .contains("Guardar documento")
    );
}
