use {
    super::*,
    core::{
        cell::Cell,
        ops::{Deref, DerefMut},
    },
    syna_flutters::{BuildContext, Component, Layout, State, StatefulWidget, Tree, Widget},
    syna_text_field::{MountedField, TextField},
};

/// Stable document handle for the host and the common replay probes.
pub struct DocumentTree {
    pub tree: Tree,
}

impl Deref for DocumentTree {
    type Target = MarkdownView;

    fn deref(&self) -> &MarkdownView {
        self.tree.component("document").unwrap()
    }
}

impl DerefMut for DocumentTree {
    fn deref_mut(&mut self) -> &mut MarkdownView {
        self.tree.component_mut("document").unwrap()
    }
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Theme,
    Type,
    Toggle,
    Top,
    Heading(usize),
}

#[derive(Default)]
pub struct ScreenState {
    pub dark: bool,
    pub large: bool,
    pub(super) pending: Option<Action>,
}

impl Deref for Reader {
    type Target = ScreenState;

    fn deref(&self) -> &ScreenState {
        self.view.tree.root_state::<Screen>().unwrap()
    }
}

impl DerefMut for Reader {
    fn deref_mut(&mut self) -> &mut ScreenState {
        self.view.tree.root_state_mut::<Screen>().unwrap()
    }
}

#[derive(Default)]
pub(super) struct Screen {
    pub source: Cell<Option<String>>,
    pub gender: String,
    pub inputs: Inputs,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Inputs {
    pub size: Size,
    pub headings: Vec<(usize, String)>,
    pub editing: bool,
    pub find: Option<bool>,
    pub words: usize,
}

impl StatefulWidget for Screen {
    type State = ScreenState;

    fn create_state(&self) -> ScreenState {
        ScreenState::default()
    }
}

fn control(child: impl Into<Widget>, key: &str, action: Action) -> Widget {
    child.into().key(key).on_activate(move |context| {
        context.set_state::<Screen>(|state| state.pending = Some(action))
    })
}

impl State<Screen> for ScreenState {
    fn build(&mut self, screen: &Screen, context: &BuildContext) -> Widget {
        let mut outline = Layout::new(Flex {
            padding: Insets {
                top: 40.,
                left: 22.,
                right: 12.,
                bottom: 0.,
            },
            gap: 19.,
            ..Default::default()
        });

        for (index, title) in &screen.inputs.headings {
            outline = outline.child(control(
                Widget::label(title),
                &format!("heading-{index}"),
                Action::Heading(*index),
            ));
        }

        let source = screen.source.take();
        let document = Component::new(
            move |ui, parent| {
                let view = MarkdownView::mount(ui, parent, source.expect("initial source"));
                ui.world
                    .set(view.root(), LayoutStyle::DIRECTION, Direction::Ltr)
                    .unwrap();
                view
            },
            MarkdownView::unmount,
        )
        .key("document");

        let grid = Layout::new(columns(if screen.inputs.size.width >= 740. {
            224.
        } else {
            0.
        }))
        .child(Widget::from(outline).key("outline"))
        .placed(GridPlacement::cell(0, 1), document);

        let mut controls = Layout::new(Absolute::default());
        let mode = if screen.inputs.editing {
            tr!("View")
        } else {
            tr!("Edit")
        };

        for (key, caption, left, right, width, action) in [
            (
                "theme",
                context.translate(&tr!("Theme")),
                Some(14.),
                None,
                82.,
                Action::Theme,
            ),
            ("type", "Aa".into(), Some(102.), None, 48., Action::Type),
            (
                "mode",
                context.translate(&mode),
                None,
                Some(60.),
                76.,
                Action::Toggle,
            ),
            ("top", "↑".into(), None, Some(14.), 40., Action::Top),
        ] {
            let button = Layout::new(Flex {
                justify: Justify::Center,
                align: Align::Center,
                ..Default::default()
            })
            .child(Widget::label(caption));
            controls = controls.placed(
                AbsolutePlacement {
                    left,
                    right,
                    bottom: Some(14.),
                    width: Some(width),
                    height: Some(40.),
                    ..Default::default()
                },
                control(button, key, action),
            );
        }

        let compact = screen.inputs.size.width < COMPACT_WIDTH;
        let inset = if compact { 14. } else { 154. };
        let slot = AbsolutePlacement {
            left: Some(inset),
            right: Some(inset),
            bottom: Some(if compact { FOOTER } else { 10. }),
            height: Some(STATUS_HEIGHT),
            ..Default::default()
        };

        let mut status = Layout::new(Flex {
            align: Align::Center,
            justify: Justify::Center,
            gap: 2.,
            ..Default::default()
        });
        if screen.inputs.find.is_none() {
            status = status
                .child(
                    Widget::label(context.translate(&word_count_message(screen.inputs.words)))
                        .key("words"),
                )
                .child(Widget::label(
                    context.translate(&editor_message(&screen.gender)),
                ));
        }
        controls = controls.placed(slot, Widget::from(status).key("status"));

        if let Some(missed) = screen.inputs.find {
            let field = Component::new(
                |ui, parent| {
                    TextField::mount(
                        ui,
                        parent,
                        tr!("Find in document"),
                        "",
                        syna::edit::Lines::Single,
                        Size {
                            width: 120.,
                            height: 30.,
                        },
                    )
                    .unwrap()
                },
                MountedField::unmount,
            )
            .key("find");

            let title = if missed { tr!("No match") } else { tr!("Find") };
            let panel = Layout::new(Absolute::default())
                .placed(
                    AbsolutePlacement {
                        left: Some(4.),
                        top: Some(12.),
                        width: Some(82.),
                        ..Default::default()
                    },
                    Widget::label(context.translate(&title)).key("find-title"),
                )
                .placed(
                    AbsolutePlacement {
                        left: Some(90.),
                        width: Some((screen.inputs.size.width - 2. * inset - 94.).max(1.)),
                        top: Some(8.),
                        height: Some(30.),
                        ..Default::default()
                    },
                    field,
                );
            controls = controls.placed(slot, Widget::from(panel).key("find-panel"));
        }

        Layout::new(Stack::default())
            .child(grid)
            .child(controls)
            .into()
    }
}
