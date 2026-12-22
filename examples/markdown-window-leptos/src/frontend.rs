//! Leptos-style composition with Syna's registered reader components.
use {
    syna::{prelude::Signal, view},
    syna_declarative::BoundDocument,
};

pub fn compose(width: Signal<f32>) -> BoundDocument {
    let inset = |width: f32| if width < 560. { 14. } else { 154. };
    let bottom = |width: f32| if width < 560. { 64. } else { 10. };

    view! {
        <Absolute>
            <Stack key="pane" absolute_width=viewport.width absolute_top=0 absolute_bottom=0>
                <Grid columns=[if viewport.width >= 740 { 224 } else { 0 }, fr(1)]
                    rows=[fr(1), if viewport.width < 560 { 110 } else { 64 }]>
                    <Column key="outline" grid_row_span=2 gap=19 top=40 left=22 right=12>
                        <Show when={viewport.width >= 740}>
                            <For each=outline.visible key=|heading| heading.id let:heading>
                                <HeadingButton text=heading.title on:click=navigate(heading.id) />
                            </For>
                        </Show>
                    </Column>
                    <MarkdownView key="document" grid_column=1 source=initial.source />
                </Grid>
                <Absolute key="controls">
                    <ToolbarButton key="theme" text=tr!("Theme") size=15 on:click=theme
                        absolute_left=14 absolute_height=40 absolute_bottom=14 absolute_width=82 />
                    <ToolbarButton key="type" text="Aa" size=16 on:click=typography
                        absolute_left=102 absolute_height=40 absolute_bottom=14 absolute_width=48 />
                    <ToolbarButton key="mode" size=15 on:click=toggle
                        text={if document.editing { tr!("View") } else { tr!("Edit") }}
                        absolute_right=60 absolute_height=40 absolute_bottom=14 absolute_width=76 />
                    <ToolbarButton key="top" text="↑" size=22 on:click=top
                        absolute_right=14 absolute_height=40 absolute_bottom=14 absolute_width=40 />
                    <Column key="status" center=true gap=2 absolute_height=46
                        absolute_left={move |context| inset(context.read(width)?)}
                        absolute_right={move |context| inset(context.read(width)?)}
                        absolute_bottom={move |context| bottom(context.read(width)?)}>
                        <Show when={find.open == false}>
                            <Label key="count" text=tr!("{count} words", count = document.words) />
                            <Label key="editor"
                                text=tr!("Last edited by {author}", author = editor.name, gender = editor.gender) />
                        </Show>
                    </Column>
                    <Show when=find.open>
                        <Absolute key="search" absolute_height=46
                            absolute_left={move |context| inset(context.read(width)?)}
                            absolute_right={move |context| inset(context.read(width)?)}
                            absolute_bottom={move |context| bottom(context.read(width)?)}>
                            <Label key="caption" text={if find.missed { tr!("No match") } else { tr!("Find") }}
                                absolute_left=4 absolute_top=12 absolute_width=82 />
                            <TextField key="find" name=tr!("Find in document") height=30
                                absolute_left=90 absolute_right=4 absolute_top=8 absolute_height=30 />
                        </Absolute>
                    </Show>
                </Absolute>
            </Stack>
            <Absolute key="divider" absolute_left=viewport.width
                absolute_width=8 absolute_top=0 absolute_bottom=0 />
        </Absolute>
    }
}
