//! Dioxus-style composition. Syna owns the signals, row identities and commands.
use {
    syna::{prelude::Signal, rsx},
    syna_declarative::BoundDocument,
};

pub fn compose(width: Signal<f32>) -> BoundDocument {
    let inset = |width: f32| if width < 560. { 14. } else { 154. };
    let bottom = |width: f32| if width < 560. { 64. } else { 10. };

    rsx! {
        Absolute {
            Stack { key: "pane", absolute_width: viewport.width, absolute_top: 0, absolute_bottom: 0,
                Grid {
                    columns: [if viewport.width >= 740 { 224 } else { 0 }, fr(1)],
                    rows: [fr(1), if viewport.width < 560 { 110 } else { 64 }],
                    Column { key: "outline", grid_row_span: 2, gap: 19, top: 40, left: 22, right: 12,
                        if viewport.width >= 740 {
                            for heading in outline.visible {
                                HeadingButton {
                                    key: "{heading.id}",
                                    text: heading.title,
                                    onclick: navigate(heading.id),
                                }
                            }
                        }
                    }
                    MarkdownView { key: "document", grid_column: 1, source: initial.source }
                }
                Absolute { key: "controls",
                    ToolbarButton {
                        key: "theme", text: tr!("Theme"), size: 15,
                        absolute_left: 14, absolute_height: 40, absolute_bottom: 14, absolute_width: 82,
                        onclick: theme,
                    }
                    ToolbarButton {
                        key: "type", text: "Aa", size: 16,
                        absolute_left: 102, absolute_height: 40, absolute_bottom: 14, absolute_width: 48,
                        onclick: typography,
                    }
                    ToolbarButton {
                        key: "mode", size: 15,
                        text: (if document.editing { tr!("View") } else { tr!("Edit") }),
                        absolute_right: 60, absolute_height: 40, absolute_bottom: 14, absolute_width: 76,
                        onclick: toggle,
                    }
                    ToolbarButton {
                        key: "top", text: "↑", size: 22,
                        absolute_right: 14, absolute_height: 40, absolute_bottom: 14, absolute_width: 40,
                        onclick: top,
                    }
                    Column {
                        key: "status", center: true, gap: 2, absolute_height: 46,
                        absolute_left: move |context| inset(context.read(width)?),
                        absolute_right: move |context| inset(context.read(width)?),
                        absolute_bottom: move |context| bottom(context.read(width)?),
                        if find.open == false {
                            Label { key: "count", text: tr!("{count} words", count = document.words) }
                            Label {
                                key: "editor",
                                text: tr!("Last edited by {author}", author = editor.name, gender = editor.gender),
                            }
                        }
                    }
                    if find.open {
                        Absolute {
                            key: "search", absolute_height: 46,
                            absolute_left: move |context| inset(context.read(width)?),
                            absolute_right: move |context| inset(context.read(width)?),
                            absolute_bottom: move |context| bottom(context.read(width)?),
                            Label {
                                key: "caption", text: (if find.missed { tr!("No match") } else { tr!("Find") }),
                                absolute_left: 4, absolute_top: 12, absolute_width: 82,
                            }
                            TextField {
                                key: "find", name: tr!("Find in document"), height: 30,
                                absolute_left: 90, absolute_right: 4, absolute_top: 8, absolute_height: 30,
                            }
                        }
                    }
                }
            }
            Absolute {
                key: "divider", absolute_left: viewport.width,
                absolute_width: 8, absolute_top: 0, absolute_bottom: 0,
            }
        }
    }
}
