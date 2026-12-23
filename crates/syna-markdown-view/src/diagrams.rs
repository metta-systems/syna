use {
    super::*,
    alloc::sync::Arc,
    syna_mermaid::{Embedded, Sheet, pele},
};

#[derive(Default)]
pub(super) struct Diagrams {
    // Cache errors too, so invalid fences cost one parse per source revision.
    rows: BTreeMap<u64, Option<Embedded>>,
    theme: Option<(Colors, Arc<Sheet>)>,
}

impl Diagrams {
    pub fn retain(&mut self, indices: &BTreeMap<u64, usize>) {
        self.rows.retain(|key, _| indices.contains_key(key));
    }

    pub fn get(&self, key: u64) -> Option<&Embedded> {
        self.rows.get(&key)?.as_ref()
    }

    pub fn height(
        &mut self,
        key: u64,
        style: DocumentStyle,
        ui: &mut Ui,
        block: &Block,
        viewport: Size,
    ) -> f32 {
        if block.kind == Kind::Mermaid
            && let Some(diagram) = self.rows.entry(key).or_insert_with(|| {
                let model = pele::parse(&block.text).ok()?;
                let drawing = model.drawing();
                (!drawing.elements.is_empty()).then(|| Embedded::new(drawing))
            })
        {
            let padding = style.block(&block.kind, viewport.width).0.padding;
            return diagram.height(padding.inner(viewport).width, style.scale)
                + padding.top
                + padding.bottom;
        }
        style.height(ui, block, viewport)
    }

    pub fn update(
        &mut self,
        key: u64,
        style: DocumentStyle,
        ui: &mut Ui,
        row: Entity,
        viewport: Size,
    ) -> bool {
        let Some(Some(diagram)) = self.rows.get_mut(&key) else {
            return false;
        };
        let colors = style.colors;
        if self
            .theme
            .as_ref()
            .is_none_or(|(previous, _)| *previous != colors)
        {
            let sheet = Sheet::from_css(&format!(
                ".pele {{ --pele-fg: #{0:08x}; --pele-line: #{0:08x}; --pele-bg: #{1:08x}; --pele-surface: #{2:08x}; --pele-border: #{3:08x}; --pele-muted: #{3:08x}; }}",
                colors.text, colors.surface, colors.panel, colors.accent
            )).expect("literal theme colors");
            self.theme = Some((colors, Arc::new(sheet)));
        }
        let layout = style.block(&Kind::Mermaid, viewport.width).0;
        ui.world
            .set(row, LayoutStyle::CONTAINER, layout.into())
            .unwrap();
        let container = ui.world.children(row).next().expect("diagram canvas");
        diagram.update(
            ui,
            Container(container),
            layout.padding.inner(viewport).width,
            style.scale,
            &self.theme.as_ref().unwrap().1,
        );
        true
    }
}
