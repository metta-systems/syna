use super::*;
use syna::headless::{Event, Frame, HeadlessApp, MemoryClipboard};
use winit::keyboard::{Key, ModifiersState, NamedKey};

impl Reader {
    pub fn headless() -> Self {
        let mut reader =
            Self::with_gender(crate::SAMPLE.to_owned(), markdown_common::EDITOR_GENDER);
        reader.clipboard = Box::<MemoryClipboard>::default();
        reader
    }
}

impl HeadlessApp for Reader {
    fn ui(&self) -> &Ui {
        &self.ui
    }
    fn semantics(&self, window: &mut syna::a11y::Window) {
        let (title, providers) = self.providers(window);
        self.ui.accessibility(window, &title, providers);
    }
    fn input(&mut self, event: Event<'_>, _: Duration) -> Result<(), String> {
        match event {
            Event::Key(name) => {
                let (key, modifiers) = crate::replay_key::replay_key(name)?;
                if key == Key::Named(NamedKey::F5) {
                    self.switch_language();
                } else {
                    self.key(&key, None, modifiers, false);
                }
            }
            Event::Text(text) if self.text_input_focused() => self.key(
                &Key::Character(text.into()),
                Some(text),
                ModifiersState::empty(),
                false,
            ),
            Event::Text(_) => return Err("no focused Markdown editor".into()),
            Event::Semantic(request) => self.dispatch_access(request),
            Event::Scroll(amount) => self.scroll(amount as f32),
            Event::Tap(point) => {
                if self.click(point) {
                    self.activate();
                }
            }
        }
        Ok(())
    }
    fn frame(&mut self, size: Size, at: Duration) -> Frame<'_> {
        self.resize(size);
        let (transaction, stats) = self.frame_at(at, true);
        Frame {
            transaction,
            extractor: &mut self.extractor,
            next_deadline: stats.next_deadline,
        }
    }
}

#[cfg(test)]
include!("../../../markdown-common/checks/headless.rs");
