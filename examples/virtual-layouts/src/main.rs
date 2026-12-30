//! Resize to reflow the notes, then use Page Down to explore the collection.
use {
    syna::{
        Size, Ui,
        extract::Extractor,
        host::{Application, Event, Frame, HostContext},
    },
    syna_flutters::{
        CustomScrollView, Expanded, SliverGrid, SliverList, SliverPersistentHeader, Text, Tree,
        Widget,
    },
};

const TITLE: &str = "Field notes";
const COUNT: usize = 100_000;

fn view() -> Widget {
    let header = SliverPersistentHeader::pinned(40., 64., |geometry| {
        Widget::from(
            Text::new("  Field notes   /   100,000 observations")
                .color(0xffffffff)
                .size(geometry.extent * 0.36),
        )
        .background(0x173d40ff)
    });
    let grid = SliverGrid::variable(
        6,
        2,
        68.,
        |index, width| 48. + (index % 3) as f32 * 12. + if width < 200. { 24. } else { 0. },
        |index| {
            let region = [
                "Estuary",
                "Woodland",
                "Marsh",
                "Shore",
                "Hills",
                "Grassland",
            ][index];
            Widget::from(Text::new(format!("  {region}")).size(20.).color(0x183e39ff))
                .background([0xc3e6dcff, 0xdaddbaff, 0xf2debaff][index % 3])
        },
    );
    let notes = SliverList::estimated(COUNT, 64., |index| {
        let sentence = [
            "Sandpipers followed the tide. ",
            "A heron waited in the shallows. ",
            "Swifts circled above the bank. ",
        ][index % 3];
        Widget::from(
            Text::new(format!(
                "  #{}   {}",
                index + 1,
                sentence.repeat(1 + index % 6)
            ))
            .size(18.),
        )
        .background(if index.is_multiple_of(2) {
            0xeaf2eeff
        } else {
            0xfaf7efff
        })
    })
    .keyed(|index| format!("note-{index}"));
    Expanded::new(
        Widget::from(
            CustomScrollView::auto()
                .gap(6.)
                .sliver(header)
                .sliver(grid)
                .sliver(notes),
        )
        .key("notes"),
    )
    .into()
}

struct Notes {
    ui: Ui,
    tree: Tree,
    extractor: Extractor,
    rebuild: bool,
}

impl Notes {
    fn new() -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(
            syna::text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
            1.,
        );
        let tree = Tree::new(ui.column());
        Self {
            ui,
            tree,
            extractor: Extractor::default(),
            rebuild: true,
        }
    }
}

impl syna::messaging::Handler<(), HostContext<'_>> for Notes {
    fn handle(&mut self, (): (), _: &mut HostContext) {}
}

impl Application for Notes {
    type Message = ();
    fn ui(&self) -> &Ui {
        &self.ui
    }
    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }
    fn semantics(&self, window: &mut syna::a11y::Window) {
        self.tree.semantics(&self.ui, window, TITLE)
    }
    fn event(&mut self, event: Event, host: &mut HostContext) {
        self.rebuild |= self.tree.event(&mut self.ui, event, host);
    }
    fn frame(&mut self, host: &mut HostContext) -> Frame {
        self.tree.frame(
            &mut self.ui,
            &mut self.extractor,
            host,
            core::mem::take(&mut self.rebuild),
            view,
        )
    }
}

fn main() -> Result<(), String> {
    syna_host_winit::run(
        Notes::new(),
        #[allow(clippy::needless_update)]
        syna_host_winit::Options {
            title: TITLE.into(),
            size: Size {
                width: 720.,
                height: 640.,
            },
            minimum: Size {
                width: 320.,
                height: 240.,
            },
            ..Default::default()
        },
    )
}

#[test]
fn resizing_and_jumping_settle_without_continuous_redraw() {
    use {
        core::time::Duration,
        syna::host::{MemoryClipboard, Viewport, Window},
    };
    let mut window = Window::new(Notes::new(), || {});
    let mut clipboard = MemoryClipboard::default();
    for width in [720., 360., 600.] {
        window.event(
            Event::Viewport(Viewport {
                size: Size {
                    width,
                    height: 640.,
                },
                scale: 1.,
            }),
            Duration::ZERO,
            &mut clipboard,
        );
        for _ in 0..8 {
            if !window.due(Duration::ZERO) {
                break;
            }
            window.frame(Duration::ZERO, &mut clipboard);
        }
        assert!(!window.due(Duration::ZERO));
        assert!(window.app.tree.stats().entities < 50);
        if width == 720. {
            assert!(window.app.tree.entity("note-0").is_some());
            assert!(window.app.tree.scroll_by("notes", 2_000_000.));
            window.app.rebuild = true;
        } else {
            assert!(window.app.tree.entity("note-0").is_none());
        }
    }
}
