//! Toolkit-independent Markdown fixtures and source operations.
#![no_std]

mod divider;
pub use divider::Divider;

pub const SAMPLE: &str = include_str!("../sample.md");
pub const KEYBOARD: &str = include_str!("../keyboard.kdl");
pub const COMPARISON: &str = include_str!("../comparison.kdl");
pub const EDITOR_GENDER: &str = "female";
pub const KEYS: &[(&str, Option<&str>, &str)] = include!("../locales/keys.rs");
pub const LANGUAGES: [(&str, &str); 5] = [
    ("en", include_str!("../locales/en.ftl")),
    ("es", include_str!("../locales/es.ftl")),
    ("ta", include_str!("../locales/ta.ftl")),
    ("ar", include_str!("../locales/ar.ftl")),
    ("he", include_str!("../locales/he.ftl")),
];

/// Find the next exact source occurrence and wrap at the end of the document.
pub fn next_match(source: &str, query: &str, start: usize) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    source
        .get(start..)?
        .find(query)
        .map(|offset| start + offset)
        .or_else(|| source.find(query))
}

/// Positions are UTF-8 bytes so adapters can compare results across storage models.
pub struct Checkpoint {
    pub source: &'static str,
    pub selection: (usize, usize),
    pub first_block: usize,
}

pub fn checkpoint(file: &str) -> Option<Checkpoint> {
    let (source, selection, first_block) = match file {
        "reader.png" | "split.png" | "restored.png" => (SAMPLE, (0, 0), 0),
        "find.png" | "table.png" => {
            let query = "Exposure notes";
            let start = SAMPLE.find(query)?;
            let first = if file == "find.png" {
                "- Focus on a bright star"
            } else {
                "Start at the **Summer Triangle**"
            };
            (SAMPLE, (start, start + query.len()), SAMPLE.find(first)?)
        }
        "paste.png" | "undo.png" | "boundary-rtl.png" | "compact-rtl.png" => {
            let text = if file == "paste.png" {
                "Draft 🌿\nDraft 🌿"
            } else {
                "Draft 🌿\n"
            };
            (text, (text.len(), text.len()), 0)
        }
        _ => return None,
    };
    Some(Checkpoint {
        source,
        selection,
        first_block,
    })
}

#[test]
fn find_wraps_only_from_valid_source_positions() {
    let source = "🌿 x 🌿";
    assert_eq!(next_match(source, "🌿", 4), Some(7));
    assert_eq!(next_match(source, "🌿", source.len()), Some(0));
    assert_eq!(next_match(source, "🌿", 1), None);
    assert_eq!(next_match(source, "", 0), None);
}
