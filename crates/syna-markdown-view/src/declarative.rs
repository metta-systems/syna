use super::*;
use syna_declarative::{
    Component, ComponentContract, Descriptor, Input, Instance, Output, Outputs, Properties, Value,
};

impl MarkdownView {
    pub const WORDS: Output<f32> = Output::new("words");
    pub const EDITING: Output<bool> = Output::new("editing");
    pub(super) fn publish(&self, ui: &mut Ui) {
        if let Some((words, editing)) = self.outputs {
            ui.world
                .set_signal(words, self.word_count() as f32)
                .unwrap();
            ui.world.set_signal(editing, self.editing()).unwrap();
        }
    }
}
impl ComponentContract for MarkdownView {
    fn describe() -> Descriptor {
        Descriptor::new("markdown-view")
            .optional("source", String::new())
            .port(Self::WORDS)
            .port(Self::EDITING)
    }
}
impl Component for MarkdownView {
    fn mount(ui: &mut Ui, parent: Container, properties: &Properties) -> Self {
        // Source seeds the edit session. Later edits belong to the document.
        let source = match &properties["source"] {
            Value::Text(source) => source.clone(),
            Value::Binding(Input::Text(signal)) => ui.world.signal_value(*signal).unwrap().clone(),
            _ => unreachable!(),
        };
        let mut view = Self::mount(ui, parent, source);
        view.outputs = Some((
            ui.world.signal(view.word_count() as f32),
            ui.world.signal(view.editing()),
        ));
        view
    }
}
impl Instance for MarkdownView {
    fn root(&self) -> Entity {
        self.root()
    }
    fn outputs(&self, outputs: &mut Outputs) {
        if let Some((words, editing)) = self.outputs {
            outputs.signal(Self::WORDS, words);
            outputs.signal(Self::EDITING, editing);
        }
    }
    fn update(&mut self, ui: &mut Ui, _: &Properties, _: &mut syna::animation::Frame) {
        if let Some(rect) = ui.layout.allocated_slot(self.root()) {
            self.resize(ui, rect.size);
        }
        self.update(ui).expect("document bindings");
    }
    fn unmount(self: Box<Self>, ui: &mut Ui) {
        Self::unmount(*self, ui)
    }
}
