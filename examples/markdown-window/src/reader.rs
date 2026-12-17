use accesskit::{Action, Node, NodeId, Role, Tree, TreeUpdate};
use alloc::{collections::BTreeMap, sync::Arc};
use core::time::Duration;
use syna::{extract::Extractor, prelude::*, scene::Transaction, text::Text};
use syna_markdown::{Document, Kind};

const PAPER: u32 = 0xfffcf5ff;
const INK: u32 = 0x203837ff;
const GREEN: u32 = 0x12665fff;
const RUST: u32 = 0xa84825ff;

fn fonts() -> Text {
    let data: [Arc<[u8]>; 3] = [
        dejavu::sans::regular().into(),
        epaint_default_fonts::HACK_REGULAR.into(),
        epaint_default_fonts::NOTO_EMOJI_REGULAR.into(),
    ];
    Text::new(data, 2 * 1024 * 1024).unwrap()
}

fn fill(ui: &mut Ui, entity: Entity, color: u32) {
    ui.world
        .set(
            entity,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color,
            },
        )
        .unwrap();
}
fn label(ui: &mut Ui, parent: Container, text: &str, size: f32, color: u32) -> Entity {
    let entity = parent.label(ui, text).0;
    ui.world.set(entity, TextStyle::SIZE, size).unwrap();
    ui.world.set(entity, TextStyle::COLOR, color).unwrap();
    entity
}
fn style(kind: &Kind, width: f32) -> (Flex, f32, u32, u32) {
    let (size, top, bottom, color, background) = match kind {
        Kind::Heading(1) => (34., 34., 14., INK, PAPER),
        Kind::Heading(_) => (24., 22., 10., GREEN, PAPER),
        Kind::Quote => (17., 15., 15., GREEN, 0xeaf0e7ff),
        Kind::Code | Kind::TableHeader => (15., 12., 12., INK, 0xeeeae2ff),
        Kind::TableRow => (15., 7., 7., INK, 0xf6f3ebff),
        Kind::Item { .. } => (16., 4., 5., INK, PAPER),
        Kind::Footnote | Kind::Rule => (14., 14., 14., RUST, PAPER),
        _ => (17., 4., 15., INK, PAPER),
    };
    let margin = ((width - 680.) / 2.).max((width * 0.07).min(42.));
    let indent = match kind {
        Kind::Item { depth } => 16. * (*depth).min(5) as f32,
        Kind::Quote => 18.,
        _ => 0.,
    };
    (
        Flex {
            padding: Insets {
                left: margin + indent,
                right: margin,
                top,
                bottom,
            },
            ..Default::default()
        },
        size,
        color,
        background,
    )
}
fn columns(side: f32) -> Grid {
    Grid::new(
        [Track::Fixed(side), Track::Fraction(1.)],
        [Track::Fraction(1.)],
    )
}
pub struct Reader {
    ui: Ui,
    grid: Container,
    sidebar: Container,
    button: Container,
    pub list: KeyedList,
    pub extractor: Extractor,
    size: Size,
    side: f32,
    document: Document,
    indices: BTreeMap<u64, usize>,
    keys: Vec<u64>,
    next: u64,
    headings: Vec<(usize, f64)>,
    outline: Vec<(usize, Entity)>,
    outline_range: core::ops::Range<usize>,
}
impl Reader {
    pub fn new(source: String) -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(fonts(), 1.);
        let root = ui.container(Stack::default());
        fill(&mut ui, root.0, PAPER);
        let grid = root.child(&mut ui, columns(0.));
        let sidebar = grid.child(
            &mut ui,
            Flex {
                padding: Insets {
                    top: 40.,
                    left: 22.,
                    right: 12.,
                    bottom: 0.,
                },
                gap: 19.,
                ..Default::default()
            },
        );
        fill(&mut ui, sidebar.0, 0xebece2ff);
        let list = KeyedList::new(&mut ui);
        ui.world.attach(grid.0, list.root.0).unwrap();
        ui.world
            .set(
                list.root.0,
                Attached::<GridPlacement>::VALUE,
                GridPlacement::cell(0, 1),
            )
            .unwrap();
        let controls = root.child(&mut ui, Absolute::default());
        let button = controls.child(
            &mut ui,
            Flex {
                justify: Justify::Center,
                align: Align::Center,
                ..Default::default()
            },
        );
        ui.world
            .set(
                button.0,
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    right: Some(14.),
                    bottom: Some(14.),
                    width: Some(40.),
                    height: Some(40.),
                    ..Default::default()
                },
            )
            .unwrap();
        fill(&mut ui, button.0, GREEN);
        label(&mut ui, button, "↑", 22., PAPER);
        let mut reader = Self {
            ui,
            grid,
            sidebar,
            button,
            list,
            extractor: Extractor::default(),
            size: Size::default(),
            side: 0.,
            document: Document::parse(""),
            indices: BTreeMap::new(),
            keys: vec![],
            next: 10,
            headings: vec![],
            outline: vec![],
            outline_range: 0..0,
        };
        reader.replace(source);
        reader
    }

    // Reuse unchanged prefix and suffix identities across a contiguous edit.
    fn replace(&mut self, source: String) {
        let document = Document::parse(source);
        let old = &self.document.blocks;
        let new = &document.blocks;
        let same = |(left, right): (&syna_markdown::Block, &syna_markdown::Block)| {
            left.text == right.text && left.kind == right.kind
        };
        let prefix = old.iter().zip(new).take_while(|pair| same(*pair)).count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take_while(|pair| same(*pair))
            .count();
        let count = new.len() - prefix - suffix;
        self.keys.splice(
            prefix..old.len() - suffix,
            self.next..self.next + count as u64,
        );
        self.next += count as u64;
        self.indices = self
            .keys
            .iter()
            .enumerate()
            .map(|(index, &key)| (key, index))
            .collect();
        self.document = document;
        self.clear_outline();
        if self.size.width > 0. {
            self.reflow(true);
        }
    }
    pub fn resize(&mut self, size: Size) {
        if self.size == size {
            return;
        }
        let first = self.size.width == 0.;
        let changed = self.size.width != size.width;
        self.size = size;
        if changed {
            self.side = if size.width >= 740. { 224. } else { 0. };
            self.ui
                .world
                .set(
                    self.grid.0,
                    LayoutStyle::CONTAINER,
                    columns(self.side).into(),
                )
                .unwrap();
            self.reflow(first);
        } else {
            self.list.resize(self.viewport(), |_| unreachable!());
        }
    }
    fn viewport(&self) -> Size {
        Size {
            width: self.size.width - self.side,
            height: self.size.height,
        }
    }
    fn reflow(&mut self, rebuild: bool) {
        let viewport = self.viewport();
        let mut offset = 0.;
        self.headings.clear();
        let mut heights = Vec::with_capacity(self.keys.len());
        for (index, block) in self.document.blocks.iter().enumerate() {
            if matches!(block.kind, Kind::Heading(_)) {
                self.headings.push((index, offset));
            }
            let (layout, size, ..) = style(&block.kind, viewport.width);
            let width = layout.padding.inner(viewport).width.max(1.);
            let text = self.ui.layout.shape_text(&block.text, size, width).unwrap();
            let height =
                text.paragraph.size.height.ceil() + layout.padding.top + layout.padding.bottom;
            offset += f64::from(height);
            heights.push(height);
        }
        if rebuild {
            self.list
                .replace(self.keys.iter().copied().zip(heights.iter().copied()));
        }
        self.list
            .resize(viewport, |key| heights[self.indices[&key]]);
        for (key, row) in self.list.rows() {
            let layout = style(
                &self.document.blocks[self.indices[&key]].kind,
                viewport.width,
            )
            .0;
            self.ui
                .world
                .set(row, LayoutStyle::CONTAINER, layout.into())
                .unwrap();
        }
    }
    pub fn scroll(&mut self, delta: f32) {
        self.list.apply(ListAction::Scroll(delta.into()));
    }
    pub fn page(&mut self, direction: f32) {
        self.scroll(direction * self.size.height * 0.87);
    }
    fn offset(&self) -> f64 {
        self.list.offset()
    }
    fn jump(&mut self, index: usize) {
        if let Some(&(_, top)) = self.headings.get(index) {
            self.list.apply(ListAction::Scroll(top - self.offset()));
        }
    }
    pub fn section(&mut self, forward: bool) {
        let offset = self.offset();
        let index = if forward {
            self.headings
                .partition_point(|&(_, top)| top <= offset + 0.5)
        } else {
            self.headings
                .partition_point(|&(_, top)| top < offset - 0.5)
                .saturating_sub(1)
        };
        self.jump(index)
    }
    fn clear_outline(&mut self) {
        for (_, entity) in self.outline.drain(..) {
            self.ui.world.despawn(entity);
        }
        self.outline_range = 0..0;
    }
    fn update_outline(&mut self) {
        let offset = self.offset();
        let active = self
            .headings
            .partition_point(|&(_, top)| top <= offset + 0.5)
            .saturating_sub(1);
        let count = if self.side > 0. {
            ((self.size.height - 90.) / 40.) as usize
        } else {
            0
        };
        let start = active
            .saturating_sub(count / 2)
            .min(self.headings.len().saturating_sub(count));
        let range = start..(start + count).min(self.headings.len());
        if self.outline_range != range {
            self.clear_outline();
            self.outline_range = range.clone();
            for index in range {
                let block = &self.document.blocks[self.headings[index].0];
                let mut title = block.text.chars().take(23).collect::<String>();
                if title.len() < block.text.len() {
                    title.push('…');
                }
                let entity = label(&mut self.ui, self.sidebar, &title, 14., INK);
                self.ui
                    .world
                    .set(entity, TextStyle::SINGLE_LINE, true)
                    .unwrap();
                self.outline.push((index, entity));
            }
        }
        for &(index, entity) in &self.outline {
            self.ui
                .world
                .set(
                    entity,
                    TextStyle::COLOR,
                    if index == active { RUST } else { INK },
                )
                .unwrap();
        }
    }
    pub fn click(&mut self, point: [f32; 2]) {
        if self.ui.input().contains_point(self.button.0, point) {
            self.scroll(-f32::MAX);
        } else if let Some(&(index, _)) = self
            .outline
            .iter()
            .find(|(_, entity)| self.ui.input().contains_point(*entity, point))
        {
            self.jump(index);
        }
    }
    pub fn frame(&mut self) -> Option<Transaction> {
        self.update_outline();
        let width = self.viewport().width;
        self.list.reconcile(&mut self.ui, |ui, key| {
            let block = &self.document.blocks[self.indices[&key]];
            let (layout, size, color, background) = style(&block.kind, width);
            let row = ui.container(layout);
            if background != PAPER {
                fill(ui, row.0, background);
            }
            label(ui, row, &block.text, size, color);
            row
        });
        let stats = self
            .ui
            .update(
                Rect {
                    size: self.size,
                    ..Default::default()
                },
                Duration::ZERO,
            )
            .unwrap();
        self.extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap()
    }
    fn screen(rect: syna::Rect, scale: f64) -> accesskit::Rect {
        accesskit::Rect {
            x0: f64::from(rect.x) * scale,
            y0: f64::from(rect.y) * scale,
            x1: f64::from(rect.x + rect.size.width) * scale,
            y1: f64::from(rect.y + rect.size.height) * scale,
        }
    }
    pub fn tree(&self, scale: f64) -> TreeUpdate {
        let mut nodes = vec![];
        let mut window = Node::new(Role::Window);
        window.set_label("Reading room");
        let mut document = Node::new(Role::Document);
        document.add_action(Action::ScrollUp);
        document.add_action(Action::ScrollDown);
        for item in self.list.semantics(|_| String::new()).items {
            let block = &self.document.blocks[item.index];
            let mut node = Node::new(match block.kind {
                Kind::Heading(_) => Role::Heading,
                Kind::Item { .. } => Role::ListItem,
                Kind::Code => Role::Code,
                _ => Role::Paragraph,
            });
            if let Kind::Heading(level) = block.kind {
                node.set_level(level as usize);
            }
            node.set_label(block.text.as_str());
            node.set_bounds(Self::screen(
                Rect {
                    x: self.side,
                    ..item.bounds
                },
                scale,
            ));
            document.push_child(NodeId(item.key));
            nodes.push((NodeId(item.key), node));
        }
        for &(index, entity) in &self.outline {
            let id = NodeId(self.keys[self.headings[index].0] | (1 << 63));
            let mut node = Node::new(Role::Button);
            node.set_label(self.document.blocks[self.headings[index].0].text.as_str());
            node.add_action(Action::Click);
            node.set_bounds(Self::screen(
                self.ui.layout.geometry(entity).unwrap().0,
                scale,
            ));
            window.push_child(id);
            nodes.push((id, node));
        }
        window.push_child(NodeId(1));
        let mut button = Node::new(Role::Button);
        button.set_label("Back to top");
        button.add_action(Action::Click);
        button.set_bounds(Self::screen(
            self.ui.layout.geometry(self.button.0).unwrap().0,
            scale,
        ));
        window.push_child(NodeId(2));
        nodes.extend([
            (NodeId(2), button),
            (NodeId(1), document),
            (NodeId(0), window),
        ]);
        TreeUpdate {
            nodes,
            tree: Some(Tree::new(NodeId(0))),
            focus: NodeId(1),
        }
    }
    pub fn access(&mut self, id: NodeId, action: Action) {
        match (id, action) {
            (NodeId(1), Action::ScrollDown) => self.page(1.),
            (NodeId(1), Action::ScrollUp) => self.page(-1.),
            (NodeId(2), Action::Click) => self.scroll(-f32::MAX),
            (_, Action::Click) => {
                if let Some(&(index, _)) = self
                    .outline
                    .iter()
                    .find(|(index, _)| self.keys[self.headings[*index].0] | (1 << 63) == id.0)
                {
                    self.jump(index)
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SAMPLE;
    fn size(width: f32) -> Size {
        Size {
            width,
            height: 420.,
        }
    }
    fn first(reader: &Reader) -> (u64, f32) {
        let item = reader.list.semantics(|_| String::new()).items.remove(0);
        let row = reader.list.mounted(item.key).unwrap();
        (item.key, reader.ui.layout.geometry(row).unwrap().0.y)
    }
    #[test]
    fn anchor_survives_reflow_and_prepend_and_matches_fresh_pixels() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.section(true);
        reader.scroll(7.);
        reader.frame();
        let anchor = first(&reader);
        assert_eq!(anchor.1, -7.);
        reader.resize(size(360.));
        reader.frame();
        assert_eq!(first(&reader), anchor);
        assert!(reader.outline.is_empty());
        let next = format!("New introduction\n\n{SAMPLE}");
        reader.replace(next.clone());
        reader.frame();
        assert_eq!(first(&reader), anchor);
        let mut fresh = Reader::new(next);
        fresh.resize(size(360.));
        fresh.scroll(reader.offset() as f32);
        fresh.frame();
        assert_eq!(reader.document, fresh.document);
        let image = |reader: &Reader| syna::render::cpu_frame(reader.extractor.scene(), 360, 420);
        assert_eq!(
            image(&reader).data_as_u8_slice(),
            image(&fresh).data_as_u8_slice()
        );
    }
    #[test]
    fn outline_and_floating_control_share_pointer_and_accessible_targets() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        let tree = reader.tree(1.5);
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.role() == Role::Heading && node.level() == Some(1))
        );
        let (id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Button && node.label() == Some("In the field"))
            .unwrap();
        reader.access(*id, Action::Click);
        reader.frame();
        assert_eq!(reader.offset(), reader.headings[2].1);
        reader.click([930., 390.]);
        assert_eq!(reader.offset(), 0.);
        let rect = reader.ui.layout.geometry(reader.outline[1].1).unwrap().0;
        reader.click([rect.x + 1., rect.y + 1.]);
        assert_eq!(reader.offset(), reader.headings[1].1);
        reader.access(NodeId(2), Action::Click);
        assert_eq!(reader.offset(), 0.);
    }
    #[test]
    fn long_tokens_wrap_in_paragraphs_and_fences() {
        let token = "abcdef012345".repeat(40);
        let mut reader = Reader::new(format!("{token}\n\n```\n{token}\n```"));
        reader.resize(size(340.));
        reader.frame();
        for index in 0..2 {
            let row = reader.list.mounted(reader.keys[index]).unwrap();
            let rect = reader.ui.layout.geometry(row).unwrap().0;
            assert!(rect.size.height > 100.);
            reader.scroll(rect.size.height);
            reader.frame();
        }
    }
}
