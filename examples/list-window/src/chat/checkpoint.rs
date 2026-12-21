use {
    super::*,
    syna::edit::{Caret, Edit},
};

#[derive(serde::Serialize, serde::Deserialize)]
struct State {
    version: u32,
    language: usize,
    overrides: BTreeMap<u64, String>,
    saved: BTreeSet<u64>,
    selected: Option<u64>,
    offset: f64,
    draft: Option<Draft>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Draft {
    key: u64,
    text: String,
    anchor: usize,
    focus: usize,
}

pub(super) fn save(chat: &Chat) -> Result<Vec<u8>, String> {
    let draft = chat.session.as_ref().map(|session| {
        let editor = session.field.editor();
        let (anchor, focus) = editor.selection();
        Draft {
            key: session.key,
            text: editor.text().to_string(),
            anchor: anchor.byte,
            focus: focus.byte,
        }
    });
    serde_json::to_vec(&State {
        version: 1,
        language: chat.language,
        overrides: chat.overrides.clone(),
        saved: chat.saved.clone(),
        selected: chat.list.selected(),
        offset: chat.list.offset(),
        draft,
    })
    .map_err(|error| error.to_string())
}

pub(super) fn restore(chat: &mut Chat, data: &[u8]) -> Result<(), String> {
    let state: State = serde_json::from_slice(data).map_err(|error| error.to_string())?;
    if state.version != 1
        || state.language >= LANGUAGES.len()
        || !state.offset.is_finite()
        || state
            .overrides
            .keys()
            .chain(&state.saved)
            .chain(&state.selected)
            .any(|key| !chat.list.contains(*key))
        || state.draft.as_ref().is_some_and(|draft| {
            !chat.list.contains(draft.key)
                || !draft.text.is_char_boundary(draft.anchor)
                || !draft.text.is_char_boundary(draft.focus)
        })
    {
        return Err("invalid chat checkpoint".into());
    }
    chat.overrides = state.overrides;
    chat.saved = state.saved;
    chat.language = state.language;
    chat.install_catalog();
    let size = core::mem::take(&mut chat.size);
    chat.resize(size);
    if let Some(key) = state.selected {
        chat.action(ListAction::Select(key));
    }
    if let Some(draft) = state.draft {
        chat.begin_edit(draft.key);
        chat.edit(Command::SelectAll);
        if draft.text.is_empty() {
            chat.edit(Command::Custom(Edit::Backspace));
        } else {
            chat.edit(Command::Custom(Edit::Insert(draft.text)));
        }
        chat.edit(Command::Custom(Edit::Select {
            anchor: Caret::at(draft.anchor),
            focus: Caret::at(draft.focus),
        }));
    }
    chat.action(ListAction::Scroll(state.offset - chat.list.offset()));
    Ok(())
}

#[test]
fn restores_chat_draft_and_selection() {
    let mut chat = Chat::new(30);
    chat.resize(Size {
        width: 800.,
        height: 600.,
    });
    chat.begin_edit(2);
    chat.edit(Command::SelectAll);
    chat.edit(Command::Custom(Edit::Insert("שלום draft".into())));
    chat.edit(Command::SelectAll);
    chat.saved.insert(3);
    let data = save(&chat).unwrap();
    let mut fresh = Chat::new(30);
    fresh.resize(chat.size);
    restore(&mut fresh, &data).unwrap();
    assert_eq!(save(&fresh).unwrap(), data);
}
