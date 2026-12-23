//! A second Syna world for inspecting a host application without modifying it.
mod accessibility;

use core::time::Duration;

extern crate alloc;

use {
    alloc::sync::Arc,
    syna_core::{Attached, Background, Entity, Label, Layout, Node, PaintStyle, TextStyle, World},
    syna_extract::Extractor,
    syna_inspect::{Formats, Graph, History, Key, Subscription, identity, node_name, origin, rect},
    syna_layout::{Rect, Size},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_text::Text,
    syna_wgpu::Gpu,
    syna_widgets::{Container, Ui},
    winit::{
        dpi::LogicalSize,
        event::{MouseButton, MouseScrollDelta, WindowEvent},
        event_loop::ActiveEventLoop,
        keyboard::{Key as InputKey, NamedKey},
        window::{Window, WindowId},
    },
};

const INK: u32 = 0xe3ededff;
const MUTED: u32 = 0xa0b9c3ff;
const MINT: u32 = 0x70e2c4ff;
const PANEL: u32 = 0x192a34ff;
const SELECT: u32 = 0x264b54ff;
const LEFT: f32 = 286.;
const ROW: f32 = 24.;
const TOP: f32 = 82.;

fn area(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        size: Size { width, height },
    }
}

fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

#[derive(Clone, Copy)]
enum Pick {
    Pane(Pane),
    Accessible(accesskit_consumer::FullNodeId),
    Entity(Entity),
    Tab(usize),
    Link(Key),
    Frame(u64),
}

struct Surface {
    ui: Ui,
    root: Container,
    extractor: Extractor,
    targets: Vec<(Rect, Pick)>,
}

impl Surface {
    fn new(text: Text) -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(text, 1.);
        let root = ui.container(Absolute::default());
        ui.world
            .set(
                root.0,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: 0x101c25ff,
                },
            )
            .unwrap();
        Self {
            ui,
            root,
            extractor: Extractor::default(),
            targets: Vec::new(),
        }
    }

    fn clear(&mut self) {
        let children: Vec<_> = self.ui.world.children(self.root.0).collect();
        for entity in children {
            self.ui.world.despawn(entity);
        }
        self.targets.clear();
    }

    fn place(&mut self, entity: Entity, bounds: Rect) {
        self.ui
            .world
            .set(
                entity,
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(bounds.x),
                    top: Some(bounds.y),
                    width: Some(bounds.size.width),
                    height: Some(bounds.size.height),
                    ..Default::default()
                },
            )
            .unwrap();
    }

    fn fill(&mut self, bounds: Rect, color: u32) {
        let part = self.root.child(&mut self.ui, Absolute::default());
        self.place(part.0, bounds);
        self.ui
            .world
            .set(
                part.0,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color,
                },
            )
            .unwrap();
    }

    fn label(&mut self, bounds: Rect, text: impl Into<String>, color: u32) {
        let entity = self.root.label(&mut self.ui, text).0;
        self.place(entity, bounds);
        self.ui
            .world
            .set(entity, TextStyle::SINGLE_LINE, true)
            .unwrap();
        self.ui.world.set(entity, TextStyle::SIZE, 13.).unwrap();
        self.ui.world.set(entity, TextStyle::COLOR, color).unwrap();
    }

    fn finish(&mut self, size: Size) {
        let stats = self
            .ui
            .update(
                Rect {
                    size,
                    ..Default::default()
                },
                Duration::ZERO,
            )
            .unwrap();
        self.extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        self.extractor.retire_through(self.extractor.scene().epoch);
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Pane {
    #[default]
    World,
    Accessibility,
}

#[derive(Default)]
struct Browser {
    pane: Pane,
    accessibility: Option<accesskit_consumer::Tree>,
    accessible: Option<accesskit_consumer::FullNodeId>,
    other_start: usize,
    selected: Option<Entity>,
    link: Option<Key>,
    sequence: Option<u64>,
    tab: usize,
    tree_start: usize,
    detail_start: usize,
    cursor: [f32; 2],
    wheel_remainder: [f32; 2],
    formats: Formats,
}

impl Browser {
    fn choose(&mut self, pick: Pick) {
        self.detail_start = 0;
        match pick {
            Pick::Pane(pane) => {
                if self.pane != pane {
                    core::mem::swap(&mut self.tree_start, &mut self.other_start);
                    self.pane = pane;
                    self.accessibility = None;
                }
            }
            Pick::Accessible(id) => self.accessible = Some(id),
            Pick::Entity(entity) => {
                self.selected = Some(entity);
                self.sequence = None;
                self.link = None;
            }
            Pick::Tab(tab) => {
                self.tab = tab;
                self.sequence = None;
                self.link = None;
            }
            Pick::Link(key) => {
                self.tab = 1;
                self.link = Some(key);
                if let Node::External((entity, _)) = key {
                    self.selected = Some(entity);
                }
            }
            Pick::Frame(sequence) => self.sequence = Some(sequence),
        }
    }

    fn click(&mut self, targets: &[(Rect, Pick)]) {
        let [x, y] = self.cursor;
        if let Some((_, pick)) = targets
            .iter()
            .rev()
            .filter(|(rect, _)| {
                x >= rect.x
                    && x < rect.x + rect.size.width
                    && y >= rect.y
                    && y < rect.y + rect.size.height
            })
            .min_by(|(left, _), (right, _)| {
                // A full-window overlay container can cover every label on the map.
                (left.size.width * left.size.height)
                    .total_cmp(&(right.size.width * right.size.height))
            })
        {
            self.choose(*pick);
        }
    }

    fn paint(
        &mut self,
        canvas: &mut Surface,
        size: Size,
        world: &World,
        layout: &Layout,
        history: &History,
    ) {
        canvas.clear();
        let rows = ((size.height - TOP - 34.) / ROW) as usize;
        canvas.fill(area(0., 0., LEFT, size.height), PANEL);
        canvas.label(area(16., 16., 250., 24.), "SYNA   /   INSPECTOR", MINT);
        for (pane, name, x, width) in [
            (Pane::World, "WORLD", 6., 94.),
            (Pane::Accessibility, "ACCESSIBILITY", 104., LEFT - 110.),
        ] {
            let region = area(x, 43., width, 30.);
            let active = pane == self.pane;
            if active {
                canvas.fill(region, SELECT);
            }
            canvas.label(
                area(x + 10., 50., width - 12., ROW),
                name,
                if active { MINT } else { MUTED },
            );
            canvas.targets.push((region, Pick::Pane(pane)));
        }
        if self.pane == Pane::Accessibility {
            self.paint_accessibility(canvas, size, rows);
            canvas.finish(size);
            return;
        }
        let tree = world.traversal().preorder();
        let width = size.width - LEFT - 32.;
        let left = LEFT + 16.;
        let selected = self
            .selected
            .filter(|&entity| world.contains(entity))
            .or_else(|| {
                history
                    .frames()
                    .back()
                    .and_then(|frame| frame.after.label)
                    .filter(|&entity| world.contains(entity))
            })
            .or_else(|| tree.first().map(|visit| visit.entity));
        self.selected = selected;
        self.tree_start = self.tree_start.min(tree.len().saturating_sub(rows));
        for (index, visit) in tree.iter().skip(self.tree_start).take(rows).enumerate() {
            let region = area(6., TOP + index as f32 * ROW, LEFT - 12., ROW);
            let active = Some(visit.entity) == selected;
            if active {
                canvas.fill(region, SELECT);
            }
            let mut types: Vec<_> = world.component_names(visit.entity).map(short).collect();
            types.sort_unstable();
            let kind = if world.get::<Label>(visit.entity).is_some() {
                "Label"
            } else {
                types.first().copied().unwrap_or("Entity")
            };
            let indent = 14. + visit.depth.min(9) as f32 * 12.;
            canvas.label(
                area(indent, region.y + 4., LEFT - indent - 8., ROW),
                format!("{}    {kind}", identity(visit.entity)),
                if active { MINT } else { INK },
            );
            canvas.targets.push((region, Pick::Entity(visit.entity)));
        }
        for (tab, name) in ["Properties", "Bindings", "Frames", "Bounds"]
            .into_iter()
            .enumerate()
        {
            let region = area(left + tab as f32 * width / 4., 10., width / 4. - 4., 30.);
            if tab == self.tab {
                canvas.fill(region, SELECT);
            }
            canvas.label(
                area(region.x + 8., 17., region.size.width - 10., 22.),
                format!("{}  {name}", tab + 1),
                if tab == self.tab { MINT } else { MUTED },
            );
            canvas.targets.push((region, Pick::Tab(tab)));
        }
        let mut lines = Vec::<(String, u32, Option<Pick>)>::new();
        let graph = Graph::capture(world);
        let stale = graph.stale(world);
        canvas.label(
            area(left, 51., width, ROW),
            format!(
                "Selected {}     {} nodes     {} stale     {} dropped frames",
                selected.map_or("-".into(), identity),
                graph.nodes.len(),
                stale.len(),
                history.dropped
            ),
            if stale.is_empty() { MUTED } else { 0xffab79ff },
        );
        #[cfg(feature = "syna-reload")]
        if self.tab == 0 {
            for patches in world
                .roots()
                .filter_map(|root| world.get::<syna_reload::Patches>(root))
            {
                for event in patches.events().rev().take(3) {
                    let color = if event.outcome == syna_reload::Outcome::Applied {
                        MINT
                    } else {
                        0xffab79ff
                    };
                    lines.push((
                        format!(
                            "Reload #{}  {:?}  {}",
                            event.revision,
                            event.outcome,
                            event
                                .files
                                .iter()
                                .filter_map(|path| path.file_name()?.to_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        color,
                        None,
                    ));
                    for line in event.details.lines() {
                        lines.push((line.to_owned(), INK, None));
                    }
                }
            }
        }
        if let Some(entity) = selected {
            match self.tab {
                0 => {
                    let snapshot = self.formats.inspect(world, layout, entity).unwrap();
                    if let Some((bounds, clip)) = snapshot.geometry {
                        lines.push((
                            format!("Layout   {}     Clip   {}", rect(bounds), rect(clip)),
                            MINT,
                            None,
                        ));
                    }
                    for component in snapshot.components {
                        lines.push((format!("+  {component}"), INK, None));
                    }
                    let mut group = "";
                    for field in snapshot.fields {
                        if field.component != group {
                            group = field.component;
                            lines.push((group.into(), MINT, None));
                        }
                        let key = Node::External((entity, field.property));
                        let linked = graph.nodes.contains_key(&key);
                        let local = if field.bound { "binding" } else { field.local };
                        lines.push((
                            format!(
                                "   {}   {}    /  {local}    /  {}",
                                field.property.name,
                                field.value,
                                origin(field.source)
                            ),
                            if linked { MINT } else { INK },
                            linked.then_some(Pick::Link(key)),
                        ));
                    }
                }
                1 => {
                    if let Some(key) = self
                        .link
                        .and_then(|key| graph.nodes.get(&key).map(|_| key))
                        .or_else(|| {
                            graph
                                .nodes
                                .keys()
                                .find(|key| {
                                    matches!(
                                        key,
                                        Node::External((owner, _)) if *owner == entity
                                    )
                                })
                                .copied()
                        })
                        .or_else(|| graph.nodes.keys().next().copied())
                    {
                        let edges = &graph.nodes[&key];
                        lines.push((
                            format!(
                                "{}    revision {}    {}",
                                node_name(key),
                                edges.revision,
                                if edges.dirty { "dirty" } else { "clean" }
                            ),
                            MINT,
                            None,
                        ));
                        for (title, keys) in [
                            ("Reads", &edges.inputs),
                            ("Subscribers", &edges.subscribers),
                        ] {
                            lines.push((format!("{title}   {}", keys.len()), MUTED, None));
                            for &next in keys {
                                lines.push((
                                    format!("   >  {}", node_name(next)),
                                    INK,
                                    Some(Pick::Link(next)),
                                ));
                            }
                        }
                    }
                    lines.push((
                        "Recent subscription changes (all owners)".into(),
                        MINT,
                        None,
                    ));
                    for (sequence, change) in history
                        .diagnostics
                        .updates()
                        .iter()
                        .rev()
                        .flat_map(|update| {
                            update
                                .subscriptions
                                .iter()
                                .map(move |change| (update.sequence, change))
                        })
                        .take(64)
                    {
                        let label = change.description();
                        let color = match change {
                            Subscription::Added(..) => INK,
                            Subscription::Removed(..) => MUTED,
                            Subscription::Stale(..) | Subscription::Retained(..) => 0xffab79ff,
                        };
                        lines.push((format!("#{sequence}  {label}"), color, None));
                    }
                    lines.push(("All graph nodes".into(), MINT, None));
                    for &key in graph.nodes.keys() {
                        lines.push((
                            node_name(key),
                            if stale.contains(&key) {
                                0xffab79ff
                            } else {
                                INK
                            },
                            Some(Pick::Link(key)),
                        ));
                    }
                }
                2 => {
                    let mut updates = history.diagnostics.for_entity(entity).rev();
                    let selected = updates
                        .find(|update| Some(update.sequence) == self.sequence)
                        .or_else(|| history.diagnostics.for_entity(entity).next_back());
                    if let Some(update) = selected {
                        lines.extend(
                            update
                                .lines(entity)
                                .into_iter()
                                .map(|line| (line, INK, None)),
                        );
                        if let Some(epoch) = update.epoch {
                            lines.push((format!("Scene epoch {epoch}"), MINT, None));
                            if let Some(frame) =
                                history.frames().iter().find(|frame| frame.epoch == epoch)
                            {
                                if let Some(damage) = frame.damage {
                                    lines.push((
                                        format!(
                                            "Frame damage   {} regions   {}",
                                            damage.count,
                                            damage.region.map_or("none".into(), rect)
                                        ),
                                        INK,
                                        None,
                                    ));
                                }
                                lines.push((
                                    format!("Independent redraws   {}", frame.redraws),
                                    MUTED,
                                    None,
                                ));
                                if frame.after.label == Some(entity) {
                                    lines.push((
                                        format!(
                                            "Block {}   {} -> {} bytes",
                                            frame
                                                .after
                                                .block
                                                .map_or("-".into(), |block| block.to_string()),
                                            frame.before.bytes,
                                            frame.after.bytes
                                        ),
                                        INK,
                                        None,
                                    ));
                                }
                            }
                        } else {
                            lines.push(("No scene transaction".into(), MUTED, None));
                        }
                    } else {
                        lines.push(("No recorded updates for this entity".into(), MUTED, None));
                    }
                    lines.push(("Recent updates for selection".into(), MINT, None));
                    for update in history.diagnostics.for_entity(entity).rev() {
                        lines.push((
                            format!("  #{}     {}", update.sequence, update.action),
                            MUTED,
                            Some(Pick::Frame(update.sequence)),
                        ));
                    }
                }
                _ => {
                    if let Some((bounds, clip)) = layout.geometry(entity) {
                        lines.push((
                            format!("Layout   {}     Clip   {}", rect(bounds), rect(clip)),
                            MINT,
                            None,
                        ));
                    }
                    if let Some((root, _)) =
                        tree.first().and_then(|visit| layout.geometry(visit.entity))
                    {
                        let scale = (width / root.size.width.max(1.))
                            .min((size.height - TOP - 90.) / root.size.height.max(1.));
                        let map = |bounds: Rect| {
                            area(
                                left + bounds.x * scale,
                                TOP + 44. + bounds.y * scale,
                                (bounds.size.width * scale).max(2.),
                                (bounds.size.height * scale).max(2.),
                            )
                        };
                        canvas.fill(map(root), PANEL);
                        for visit in tree.iter().take(512) {
                            if let Some((bounds, clip)) = layout.geometry(visit.entity)
                                && let Some(visible) = bounds
                                    .intersect(clip)
                                    .and_then(|region| region.intersect(root))
                            {
                                let region = map(visible);
                                canvas.fill(region, 0x6995a622);
                                canvas.targets.push((region, Pick::Entity(visit.entity)));
                            }
                        }
                        if let Some((bounds, _)) = layout.geometry(entity)
                            && let Some(region) = bounds.intersect(root)
                        {
                            canvas.fill(map(region), 0x70e2c4cc);
                        }
                    }
                }
            }
        }
        self.detail_start = self.detail_start.min(lines.len().saturating_sub(rows));
        for (index, (text, color, pick)) in lines
            .into_iter()
            .skip(self.detail_start)
            .take(rows)
            .enumerate()
        {
            let region = area(left, TOP + index as f32 * ROW, width, ROW);
            canvas.label(region, text, color);
            if let Some(pick) = pick {
                canvas.targets.push((region, pick));
            }
        }
        canvas.label(
            area(left, size.height - 27., width, 22.),
            "Scroll either pane    /    1–4 tabs    /    Esc close",
            MUTED,
        );
        canvas.finish(size);
    }
}

/// Owns the secondary window. Route only its events here.
pub struct Inspector {
    window: Arc<Window>,
    gpu: Gpu,
    extent: (u32, u32),
    canvas: Surface,
    browser: Browser,
}

impl Inspector {
    pub fn open(events: &ActiveEventLoop, text: Text) -> Result<Self, String> {
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title("Syna Inspector")
                        .with_active(false)
                        .with_inner_size(LogicalSize::new(1024, 720))
                        .with_min_inner_size(LogicalSize::new(800, 420)),
                )
                .map_err(|error| error.to_string())?,
        );
        let extent: (u32, u32) = window.inner_size().into();
        let gpu = Gpu::window(window.clone(), extent.0, extent.1)?;
        Ok(Self {
            window,
            gpu,
            extent,
            canvas: Surface::new(text),
            browser: Browser::default(),
        })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn refresh(&self) {
        self.window.request_redraw();
    }

    /// Supply the inspected window's complete AccessKit snapshot on redraw.
    /// The producer is skipped while browsing the world.
    pub fn update_accessibility(
        &mut self,
        focused: bool,
        snapshot: impl FnOnce() -> accesskit::TreeUpdate,
    ) {
        if self.browser.pane == Pane::Accessibility {
            self.browser.accessibility = Some(accesskit_consumer::Tree::new(snapshot(), focused));
        }
    }

    pub fn formats(&mut self) -> &mut Formats {
        &mut self.browser.formats
    }

    pub fn presented(&self) -> bool {
        self.gpu.last_draw_presented()
    }

    /// Returns false when the host should drop this inspector.
    pub fn event(
        &mut self,
        event: WindowEvent,
        world: &World,
        layout: &Layout,
        history: &History,
    ) -> Result<bool, String> {
        let scale = self.window.scale_factor();
        match event {
            WindowEvent::CloseRequested => return Ok(false),
            WindowEvent::CursorMoved { position, .. } => {
                self.browser.cursor = position.to_logical::<f32>(scale).into();
                return Ok(true);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } if state.is_pressed() => self.browser.click(&self.canvas.targets),
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * 3.,
                    MouseScrollDelta::PixelDelta(point) => point.to_logical::<f32>(scale).y / ROW,
                };
                let pane = usize::from(self.browser.cursor[0] >= LEFT);
                let movement = self.browser.wheel_remainder[pane] - amount;
                self.browser.wheel_remainder[pane] = movement.fract();
                if movement.abs() < 1. {
                    return Ok(true);
                }
                let start = if self.browser.cursor[0] < LEFT {
                    &mut self.browser.tree_start
                } else {
                    &mut self.browser.detail_start
                };
                *start = start.saturating_add_signed(movement as isize);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                match &event.logical_key {
                    InputKey::Named(NamedKey::Escape | NamedKey::F12) => return Ok(false),
                    InputKey::Character(key) if key.eq_ignore_ascii_case("w") => {
                        self.browser.choose(Pick::Pane(Pane::World))
                    }
                    InputKey::Character(key) if key.eq_ignore_ascii_case("a") => {
                        self.browser.choose(Pick::Pane(Pane::Accessibility))
                    }
                    InputKey::Character(key)
                        if self.browser.pane == Pane::World
                            && matches!(key.as_str(), "1" | "2" | "3" | "4") =>
                    {
                        self.browser
                            .choose(Pick::Tab((key.as_bytes()[0] - b'1') as usize))
                    }
                    _ => return Ok(true),
                }
            }
            WindowEvent::RedrawRequested => {
                let physical = self.window.inner_size();
                if physical.width == 0 || physical.height == 0 {
                    return Ok(true);
                }
                let logical = physical.to_logical::<f32>(scale);
                if self.extent != (physical.width, physical.height) {
                    self.extent = physical.into();
                    self.gpu.resize(physical.width, physical.height);
                    self.gpu.size_surface(physical.width, physical.height);
                }
                self.browser.paint(
                    &mut self.canvas,
                    Size {
                        width: logical.width,
                        height: logical.height,
                    },
                    world,
                    layout,
                    history,
                );
                self.gpu
                    .draw_scaled(self.canvas.extractor.scene(), None, scale as f32)?;
                return Ok(true);
            }
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(false) => {}
            _ => return Ok(true),
        }
        self.refresh();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_browses_filtered_text_without_moving_application_focus() {
        use accesskit::{Node, NodeId, Role, TreeInfo, TreeUpdate};
        let ui = Ui::default();
        let history = History::new(4);
        let fonts = Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap();
        let mut canvas = Surface::new(fonts);
        let mut browser = Browser::default();
        let paint = |browser: &mut Browser, canvas: &mut Surface| {
            browser.paint(
                canvas,
                Size {
                    width: 960.,
                    height: 540.,
                },
                &ui.world,
                &ui.layout,
                &history,
            );
        };
        paint(&mut browser, &mut canvas);
        browser.cursor = [150., 54.];
        browser.click(&canvas.targets);
        assert!(browser.pane == Pane::Accessibility);
        let mut window = Node::new(Role::Window);
        window.push_child(NodeId(1));
        let mut document = Node::new(Role::Document);
        document.push_child(NodeId(2));
        let mut label = Node::new(Role::Label);
        label.set_value("A field guide to watching the sky from Tenerife.");
        label.add_action(accesskit::Action::Focus);
        label.add_action(accesskit::Action::ScrollIntoView);
        label.push_child(NodeId(3));
        let mut run = Node::new(Role::TextRun);
        run.set_value(label.value().unwrap());
        run.set_character_lengths(vec![1; label.value().unwrap().len()]);
        browser.accessibility = Some(accesskit_consumer::Tree::new(
            TreeUpdate {
                tree_id: accesskit::TreeId::ROOT,
                nodes: vec![
                    (NodeId(0), window),
                    (NodeId(1), document),
                    (NodeId(2), label),
                    (NodeId(3), run),
                ],
                tree: Some(TreeInfo::new(NodeId(0))),
                focus: NodeId(1),
            },
            false,
        ));
        paint(&mut browser, &mut canvas);
        let id = |browser: &Browser, index| {
            browser
                .accessibility
                .as_ref()
                .unwrap()
                .state()
                .node_by_tree_local_id(NodeId(index), accesskit::TreeId::ROOT)
                .unwrap()
                .id()
        };
        assert_eq!(browser.accessible, Some(id(&browser, 1)));
        assert_eq!(
            canvas
                .targets
                .iter()
                .filter(|(_, pick)| matches!(pick, Pick::Accessible(_)))
                .count(),
            3
        );
        browser.cursor = [90., TOP + 2.5 * ROW];
        browser.click(&canvas.targets);
        paint(&mut browser, &mut canvas);
        assert_eq!(browser.accessible, Some(id(&browser, 2)));
        assert_eq!(
            browser
                .accessibility
                .as_ref()
                .unwrap()
                .state()
                .focus_id_in_tree(),
            id(&browser, 1)
        );
        assert!(canvas.ui.world.children(canvas.root.0).any(|entity| {
            canvas
                .ui
                .world
                .resolve(entity, Label::TEXT)
                .is_some_and(|text| text.value.starts_with("Value   A field guide"))
        }));
        if let Some(directory) = std::env::var_os("SYNA_INSPECT_PREVIEW") {
            let image = syna_render::cpu_frame(canvas.extractor.scene(), 960, 540);
            std::fs::write(
                std::path::PathBuf::from(directory).join("accessibility.png"),
                image.into_png().unwrap(),
            )
            .unwrap();
        }
        browser.cursor = [45., 54.];
        browser.click(&canvas.targets);
        assert!(browser.pane == Pane::World && browser.accessibility.is_none());
    }

    #[test]
    fn all_tabs_render_in_an_independent_world() {
        let mut ui = Ui::default();
        let column = ui.column();
        let label = column.label(&mut ui, "Private document");
        let signal = ui.world.signal(16.);
        ui.world
            .bind(label.0, TextStyle::SIZE, move |context| {
                context.read(signal)
            })
            .unwrap();
        let mut history = History::new(4);
        history.diagnostics.begin(&ui.world, &mut ui.layout);
        ui.update(area(0., 0., 600., 420.), Duration::ZERO).unwrap();
        history
            .diagnostics
            .finish(&ui.world, &ui.layout, None, "mount");
        history.diagnostics.begin(&ui.world, &mut ui.layout);
        ui.world.set_signal(signal, 20.).unwrap();
        ui.update(area(0., 0., 600., 420.), Duration::ZERO).unwrap();
        history
            .diagnostics
            .finish(&ui.world, &ui.layout, None, "zoom");
        let stats = ui.world.binding_stats();
        let fonts = Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap();
        let mut canvas = Surface::new(fonts);
        let mut browser = Browser::default();
        browser.choose(Pick::Entity(label.0));
        for tab in 0..4 {
            browser.choose(Pick::Tab(tab));
            browser.paint(
                &mut canvas,
                Size {
                    width: 960.,
                    height: 540.,
                },
                &ui.world,
                &ui.layout,
                &history,
            );
            assert!(canvas.extractor.scene().items().len() > 6);
            if tab == 2 {
                let shows = |canvas: &Surface, needle: &str| {
                    canvas.ui.world.children(canvas.root.0).any(|entity| {
                        canvas
                            .ui
                            .world
                            .resolve(entity, Label::TEXT)
                            .is_some_and(|text| text.value.contains(needle))
                    })
                };
                assert!(shows(&canvas, "feeds"));
                browser.choose(Pick::Frame(1));
                browser.choose(Pick::Entity(column.0));
                assert_eq!(browser.sequence, None);
                browser.paint(
                    &mut canvas,
                    Size {
                        width: 960.,
                        height: 540.,
                    },
                    &ui.world,
                    &ui.layout,
                    &history,
                );
                assert!(shows(&canvas, &format!("entity {}", identity(column.0))));
                assert!(!shows(&canvas, "feeds"));
                browser.choose(Pick::Entity(label.0));
            }
            if let Some(directory) = std::env::var_os("SYNA_INSPECT_PREVIEW") {
                let image = syna_render::cpu_frame(canvas.extractor.scene(), 960, 540);
                std::fs::write(
                    std::path::PathBuf::from(directory).join(format!("panel-{tab}.png")),
                    image.into_png().unwrap(),
                )
                .unwrap();
            }
        }
        browser.cursor = [500., 20.];
        browser.click(&canvas.targets);
        assert_eq!(browser.tab, 1);
        browser.click(&[
            (area(445., 10., 120., 20.), Pick::Entity(label.0)),
            (area(0., 0., 960., 540.), Pick::Entity(column.0)),
        ]);
        assert_eq!(browser.selected, Some(label.0));
        assert_eq!(ui.world.binding_stats(), stats);
        assert_eq!(
            ui.world.resolve(label.0, Label::TEXT).unwrap().value,
            "Private document"
        );
    }
}
