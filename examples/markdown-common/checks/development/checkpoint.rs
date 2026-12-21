use super::*;

#[derive(serde::Serialize, serde::Deserialize)]
struct State {
    version: u32,
    source: String,
    anchor: usize,
    focus: usize,
    offset: f64,
    editing: bool,
    dark: bool,
    large: bool,
    language: usize,
}

pub(super) fn save(reader: &Reader) -> Result<Vec<u8>, String> {
    let (anchor, focus) = reader.view.selection();
    serde_json::to_vec(&State {
        version: 1,
        source: reader.view.source().to_string(),
        anchor: anchor.byte,
        focus: focus.byte,
        offset: reader.offset(),
        editing: reader.view.editing(),
        dark: reader.dark,
        large: reader.large,
        language: reader.language,
    })
    .map_err(|error| error.to_string())
}

pub(super) fn restore(reader: &mut Reader, data: &[u8]) -> Result<(), String> {
    let state: State = serde_json::from_slice(data).map_err(|error| error.to_string())?;
    if state.version != 1
        || state.language >= LANGUAGES.len()
        || !state.source.is_char_boundary(state.anchor)
        || !state.source.is_char_boundary(state.focus)
        || !state.offset.is_finite()
    {
        return Err("invalid Markdown checkpoint".into());
    }
    reader.view.replace(&mut reader.ui, state.source);
    reader.set_language(state.language);
    if state.dark != reader.dark {
        reader.switch_colors();
    }
    if state.large != reader.large {
        reader.switch_type();
    }
    if !reader.view.editing() {
        reader.toggle();
    }
    reader.edit(Command::Custom(Edit::Select {
        anchor: Caret::at(state.anchor),
        focus: Caret::at(state.focus),
    }));
    if !state.editing {
        reader.toggle();
    }
    reader.scroll((state.offset - reader.offset()) as f32);
    Ok(())
}

#[test]
fn restores_unicode_draft_and_selection() {
    let mut reader = Reader::new("שלום draft".into());
    reader.resize(Size {
        width: 800.,
        height: 600.,
    });
    reader.toggle();
    reader.edit(Command::SelectAll);
    reader.switch_colors();
    reader.switch_language();
    let data = save(&reader).unwrap();
    let mut fresh = Reader::new("old".into());
    fresh.resize(Size {
        width: 800.,
        height: 600.,
    });
    restore(&mut fresh, &data).unwrap();
    assert_eq!(save(&fresh).unwrap(), data);
}
