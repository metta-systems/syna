use {
    crate::model::*,
    std::rc::Rc,
    syna::{
        Align, Insets, Size,
        core::Bitmap,
        overflow::OverflowBar,
        paint::{Brush, Point},
        tr,
        wrap::Wrap,
    },
    syna_flutters::{
        AspectRatio, BoxConstraints, BoxFit, BuildContext, CarouselView, ConsumerWidget,
        CustomScrollView, EventContext, Expanded, FractionallySizedBox, Image, Layout,
        LayoutBuilder, SliverFillRemaining, SliverGrid, SliverList, SliverPadding,
        SliverPersistentHeader, SliverToBoxAdapter, Text, TextField, Widget, column, row,
    },
    syna_providers::{AsyncValue, ProviderRef},
    syna_yaru::{Icons, action, panel},
};

pub struct Art {
    pub icons: Icons,
    pub gallery: Vec<Bitmap>,
    pub colors: syna::Colors,
}

pub struct Store(pub Rc<Art>);

const GAP: f32 = 16.;

fn spacer() -> Expanded {
    Expanded::new(column![])
}

fn heading(title: impl Into<String>) -> Text {
    Text::new(title).size(20.)
}

fn small(label: impl Into<String>) -> Text {
    Text::new(label).size(14.66).color(0x727272ff)
}

fn icon(art: &Art, name: &str, size: f32) -> Widget {
    Image::bitmap(art.icons.get(name)).sized(size, size)
}

fn package_icon(art: &Art, entry: &Entry, size: f32) -> Widget {
    Image::bitmap(
        entry
            .image
            .clone()
            .unwrap_or_else(|| art.icons.get(entry.icon)),
    )
    .sized(size, size)
}

fn section_name(context: &BuildContext, section: Section) -> String {
    use Section::*;
    context.translate(&match section {
        Explore => tr!("Explore"),
        Featured => tr!("Featured"),
        Productivity => tr!("Productivity"),
        Development => tr!("Development"),
        Games => tr!("Games"),
        Manage => tr!("Manage"),
        Addons => tr!("Add-ons"),
        About => tr!("About"),
        Category(slug) => match slug {
            "art-and-design" => tr!("Art and Design"),
            "books-and-reference" => tr!("Books and Reference"),
            "devices-and-iot" => tr!("Devices and IoT"),
            "education" => tr!("Education"),
            "entertainment" => tr!("Entertainment"),
            "finance" => tr!("Finance"),
            "health-and-fitness" => tr!("Health and Fitness"),
            "music-and-audio" => tr!("Music and Audio"),
            "news-and-weather" => tr!("News and Weather"),
            "personalisation" => tr!("Personalisation"),
            "photo-and-video" => tr!("Photo and Video"),
            "science" => tr!("Science"),
            "security" => tr!("Security"),
            "server-and-cloud" => tr!("Server and Cloud"),
            "social" => tr!("Social"),
            "game-dev" => tr!("Game Development"),
            "game-emulators" => tr!("Emulators"),
            "gnome-games" => tr!("GNOME Games"),
            "kde-games" => tr!("KDE Games"),
            "game-launchers" => tr!("Game Launchers"),
            "game-content-creation" => tr!("Content Creation"),
            "ubuntu-desktop" => tr!("Ubuntu Desktop"),
            _ => tr!("Utilities"),
        },
    })
}

struct Dimensions {
    rail: f32,
    content: Size,
    inset: f32,
    compact: bool,
    top: f32,
}

impl Dimensions {
    fn new(view: Size) -> Self {
        let compact = view.width < 800.;
        let rail = if compact { 58. } else { 210. };
        let available = (view.width - rail).max(0.);
        let maximum = if view.width >= 1680. {
            1272.
        } else if view.width >= 1080. {
            848.
        } else {
            556.
        };
        let width = (available - 32.).clamp(1., maximum);
        Self {
            rail,
            compact,
            top: 34.,
            content: Size {
                width,
                height: (view.height - 78.).max(1.),
            },
            inset: (available - width).max(0.) / 2.,
        }
    }
}

// Use the same icon paths as Yaru's Flutter font, with explicit foreground
// colors so symbols do not pick up a full-color desktop icon of the same name.
fn symbol(name: &'static str, size: u16, ink: u8) -> Widget {
    thread_local! {
        static CACHE: std::cell::RefCell<std::collections::HashMap<(&'static str,u16,u8),Bitmap>> = Default::default();
    }
    let bitmap = CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry((name, size, ink))
            .or_insert_with(|| {
                let bytes = include!(concat!(env!("OUT_DIR"), "/symbols.rs"));
                let mut bitmap =
                    syna::assets::decode_svg_icon(bytes, size).expect("bundled Yaru icon");
                for pixel in std::sync::Arc::make_mut(&mut bitmap.pixels)
                    .as_chunks_mut::<4>()
                    .0
                {
                    pixel[..3].fill(ink);
                }
                bitmap
            })
            .clone()
    });
    Image::bitmap(bitmap).sized(size as f32, size as f32)
}

fn rail(
    context: &BuildContext,
    reference: &ProviderRef,
    art: &Art,
    dimensions: &Dimensions,
    current: Section,
    detail: bool,
) -> Widget {
    use Section::*;
    let count = reference.watch(pending_updates()).len();
    let tile = |section, outline, filled| {
        let active = section == current;
        let mut label = section_name(context, section);
        let mut line = row![symbol(
            if active { filled } else { outline },
            20,
            if active { 0x36 } else { 0x66 }
        )]
        .align(Align::Center)
        .gap(14.)
        .padding(Insets {
            left: if dimensions.compact { 11. } else { 16. },
            right: 14.,
            top: 10.,
            bottom: 10.,
        });
        if !dimensions.compact {
            line = line.child(Expanded::new(
                Text::new(&label).size(14.66).color(0x454545ff),
            ));
        }
        if section == Manage && count > 0 {
            label.push_str(&format!(" · {count}"));
            if !dimensions.compact {
                let width = (count.to_string().len() as f32 * 6. + 8.).max(16.);
                line = line.child(
                    panel(
                        row![
                            spacer(),
                            Text::new(count.to_string()).size(10.).color(0xffffffff),
                            spacer()
                        ]
                        .align(Align::Center),
                        Size { width, height: 16. },
                        Brush::Solid(reference.watch(suggested_color())),
                        0,
                    )
                    .sized(width, 16.)
                    .key("manage-badge"),
                );
            }
        }
        let tile = if active {
            panel(
                line,
                Size {
                    width: dimensions.rail - 16.,
                    height: 44.,
                },
                Brush::Solid(0xe9e9e9ff),
                0,
            )
        } else {
            Widget::from(line)
        };
        tile.on_tap(label, move |context| {
            if detail {
                back(context);
            }
            let reset = context.read(search_reset());
            context.set(search_reset(), reset + 1);
            context.set(query(), String::new());
            context.set(open_filter(), None);
            context.set(crate::model::section(), section);
            context.focus_after_build(format!("tab-{section:?}"));
        })
        .fixed(44.)
        .key(format!("tab-{section:?}"))
    };
    let title = if dimensions.compact {
        icon(art, "app-center", 28.)
    } else {
        Text::new(context.translate(&tr!("App Center")))
            .size(14.66)
            .color(0x646464ff)
            .into()
    };
    Widget::from(
        column![
            Widget::from(
                row![spacer(), title, spacer()]
                    .align(Align::Center)
                    .padding(Insets {
                        bottom: 12.,
                        ..Default::default()
                    })
            )
            .fixed(40.),
            tile(Explore, "compass", "compass-filled"),
            tile(Featured, "star", "star-filled"),
            tile(Productivity, "clock", "clock-filled"),
            tile(Development, "wrench", "wrench-filled"),
            tile(Games, "games", "games-filled"),
            spacer(),
            tile(Manage, "app-grid", "app-grid"),
            tile(Addons, "puzzle_piece", "puzzle_piece_filled"),
            tile(About, "question", "question-filled")
        ]
        .gap(2.)
        .padding(Insets::all(8.)),
    )
    .painted([syna::paint::Layer::Fill {
        shape: syna::paint::Shape::Rounded {
            rect: syna::paint::Rect::new(
                f64::from(dimensions.rail - 1.),
                0.,
                f64::from(dimensions.rail),
                f64::from(context.viewport.height),
            ),
            radius: 0.,
        },
        brush: Brush::Solid(0xd0d0d0ff),
    }])
    .background(art.colors.surface)
    .fixed(dimensions.rail)
}

const CONTROLS: f32 = if cfg!(target_os = "linux") { 112. } else { 0. };

fn title_bar(context: &BuildContext, reference: &ProviderRef, header: Widget) -> Widget {
    if !cfg!(target_os = "linux") {
        return header;
    }
    let control = |icon, label, action| {
        Widget::from(
            row![symbol(icon, 18, 0x55)]
                .align(Align::Center)
                .padding(Insets::all(3.)),
        )
        .painted([syna::paint::Layer::Fill {
            shape: syna::paint::Shape::Rounded {
                rect: syna::paint::Rect::new(0., 0., 24., 24.),
                radius: 12.,
            },
            brush: Brush::Solid(0xeeeeeeff),
        }])
        .on_tap(context.translate(&label), move |ctx| {
            ctx.set(title_button(), Some(action))
        })
        .sized(24., 24.)
        .key(format!("window-{icon}"))
    };
    let restore = reference.watch(maximized());
    row![
        Expanded::new(header),
        control("minimize", tr!("Minimize"), TitleButton::Minimize),
        control(
            if restore { "restore" } else { "maximize" },
            if restore {
                tr!("Restore")
            } else {
                tr!("Maximize")
            },
            TitleButton::Maximize
        ),
        control("close", tr!("Close"), TitleButton::Close)
    ]
    .gap(12.)
    .align(Align::Center)
    .padding(Insets {
        right: 4.,
        ..Insets::all(0.)
    })
    .into()
}

fn shell(art: &Art, dimensions: &Dimensions, rail: Widget, header: Widget, page: Widget) -> Widget {
    let inset = dimensions.inset;
    let body = column![
        header.fixed(44.),
        Widget::from(column![Expanded::new(page)].padding(Insets {
            left: inset,
            right: inset,
            top: dimensions.top,
            bottom: 0.
        }))
        .flex(syna::FlexItem::weighted(1.))
    ];
    Widget::from(row![rail, Expanded::new(body)]).background(art.colors.panel)
}

impl ConsumerWidget for Store {
    fn build(&self, context: &BuildContext, reference: &ProviderRef) -> Widget {
        let mut dimensions = Dimensions::new(context.viewport);
        if let Some(page) = reference.watch(direct()) {
            return Auxiliary(page, self.0.clone()).build(context, reference);
        }
        if reference.watch(landing())
            && let Some(id) = reference.watch(selected())
        {
            return Details(id, self.0.clone()).build(context, reference);
        }
        let section = reference.watch(section());
        if section == Section::Manage {
            // The initial gap scrolls away with the heading. Keep rows
            // visible all the way up to the fixed search bar.
            dimensions.content.height += dimensions.top;
            dimensions.top = 0.;
        }
        let term = reference.watch(query());
        let reset = reference.watch(search_reset());
        let entries = if reference.watch(live()) || term.is_empty() || section == Section::Manage {
            reference.watch(results())
        } else {
            match reference.watch(search_request()) {
                AsyncValue::Data(entries) => entries,
                _ => Vec::new(),
            }
        };
        let search = TextField::new(tr!("Search for apps"), &term)
            .on_changed(|context, value| {
                context.set(suggesting(), !value.is_empty());
                context.set(query(), value);
                if matches!(
                    context.read(crate::model::section()),
                    Section::Manage | Section::About | Section::Addons
                ) {
                    context.set(crate::model::section(), Section::Explore);
                    context.focus_after_build("search")
                }
            })
            .key("search");
        let available = context.viewport.width - dimensions.rail - CONTROLS;
        let width = dimensions
            .content
            .width
            .min(416.)
            .min((available - 16.).max(1.));
        let input = panel(
            row![
                symbol("magnifying-glass", 16, 0x88),
                Expanded::new(search),
                symbol("edit-clear", 16, 0x88)
                    .on_tap(context.translate(&tr!("Clear search")), |ctx| {
                        ctx.set(query(), String::new());
                        let reset = ctx.read(search_reset());
                        ctx.set(search_reset(), reset + 1);
                        ctx.focus_after_build("search");
                    })
                    .sized(20., 20.)
                    .key("clear-search")
            ]
            .gap(8.)
            .align(Align::Center)
            .padding(Insets {
                left: 9.,
                right: 6.,
                top: 2.,
                bottom: 2.,
            }),
            Size { width, height: 38. },
            Brush::Solid(self.0.colors.panel),
            0xdcdcdcff,
        )
        .sized(width, 38.)
        .key("search-box");
        let header = Widget::from(
            row![spacer(), input, spacer()]
                .align(Align::Center)
                .padding(Insets {
                    left: CONTROLS.min((available - width - 16.).max(0.)),
                    ..Insets::all(0.)
                }),
        )
        .key(format!("header-{reset}"));

        let waiting = reference.watch(live())
            && term.is_empty()
            && !matches!(section, Section::Addons | Section::About)
            && reference.select(search_request(), |state| {
                matches!(state, AsyncValue::Loading)
            });
        let body = match section {
            Section::Addons => addons(context, reference, &self.0, dimensions.content),
            Section::Manage => manage(context, reference, &self.0, entries, dimensions.content),
            Section::About => about(context, reference, &self.0, dimensions.content),
            _ => explore(
                context,
                reference,
                &self.0,
                section,
                term,
                entries,
                dimensions.content,
            ),
        };
        let body = if waiting {
            body
        } else {
            Widget::from(column![Expanded::new(body)])
                .key(format!("page-{section:?}"))
                .flow(syna::Flow::new(
                    1.,
                    syna::animation::Timing {
                        easing: syna::animation::Easing::EaseInOut,
                        ..syna::animation::Timing::millis(280)
                    },
                    |progress, _, size, _| {
                        syna::paint::Affine::translate((
                            0.,
                            f64::from(size.height * 0.1 * (1. - progress)),
                        ))
                    },
                ))
        };
        shell(
            &self.0,
            &dimensions,
            rail(context, reference, &self.0, &dimensions, section, false),
            title_bar(context, reference, header),
            body,
        )
    }
}

fn about(context: &BuildContext, reference: &ProviderRef, art: &Art, size: Size) -> Widget {
    let mut scroll = with_notice(CustomScrollView::new(size).gap(14.), context, reference)
        .sliver(SliverToBoxAdapter::new(
            156.,
            column![
                row![spacer(), icon(art, "app-center", 92.), spacer()],
                row![
                    spacer(),
                    heading(context.translate(&tr!("App Center"))),
                    spacer()
                ]
            ]
            .gap(20.),
        ))
        .sliver(SliverToBoxAdapter::new(
            48.,
            heading(context.translate(&tr!("Ubuntu App Center contributors"))),
        ));
    let online = reference.watch(live());
    let list = if online {
        reference.watch(contributors())
    } else {
        Some(AsyncValue::Data(vec![
            "Ubuntu".to_owned(),
            "Canonical".to_owned(),
        ]))
    };
    match list {
        Some(AsyncValue::Data(names)) => {
            let columns = (size.width / 182.).floor().max(1.) as usize;
            scroll = scroll.sliver(SliverGrid::builder(
                names.len(),
                columns,
                44.,
                move |index| {
                    let name = names[index].clone();
                    let url = format!("https://github.com/{name}");
                    let label =
                        Widget::from(row![Text::new(&name).size(14.66)].padding(Insets::all(6.)));
                    if online {
                        label
                            .on_tap(name, move |ctx| ctx.set(destination(), Some(url.clone())))
                            .key(format!("author-{index}"))
                    } else {
                        label
                    }
                },
            ));
        }
        Some(AsyncValue::Error(_)) => {
            scroll = scroll.sliver(SliverToBoxAdapter::new(
                52.,
                row![
                    action(context.translate(&tr!("Retry")), false, |ctx| ctx
                        .set(contributors(), None))
                    .key("retry-contributors")
                ],
            ))
        }
        _ => {
            scroll = scroll.sliver(SliverToBoxAdapter::new(
                44.,
                small(context.translate(&tr!("Loading…"))),
            ))
        }
    }
    let community = context.translate(&tr!("Find us on GitHub"));
    scroll = scroll.sliver(SliverToBoxAdapter::new(
        46.,
        heading(context.translate(&tr!("Contribute or report a bug"))),
    ));
    let link = if online {
        action(community, false, |ctx| {
            ctx.set(
                destination(),
                Some("https://github.com/ubuntu/app-center".into()),
            )
        })
        .key("community")
    } else {
        small("github.com/ubuntu/app-center").into()
    };
    scroll
        .sliver(SliverToBoxAdapter::new(58., row![link]))
        .into()
}

fn banner(
    context: &BuildContext,
    art: &Rc<Art>,
    size: Size,
    picks: &[Entry],
    section: Section,
) -> Widget {
    let (heading, colors) = match section {
        Section::Development => (
            tr!("Must-have snaps for developers"),
            [0xb41601ff, 0xfeac0cff],
        ),
        Section::Category("art-and-design") => (tr!("Art and Design"), [0x12224bff, 0xd27ed9ff]),
        Section::Category("ubuntu-desktop") => {
            (tr!("Jump start your desktop"), [0x320a39ff, 0x0a737eff])
        }
        Section::Productivity => (
            tr!("Cross one thing off your to-do list"),
            [0x12224bff, 0xd27ed9ff],
        ),
        _ => (tr!("Featured Snaps"), [0x271658ff, 0x3be173ff]),
    };
    let featured = section == Section::Featured;
    let label = context.translate(&tr!("Discover more"));
    let width = label.chars().count() as f32 * 7.5 + 28.;
    let discover = panel(
        row![
            spacer(),
            Text::new(&label).size(14.).color(0xffffffff),
            spacer()
        ]
        .align(Align::Center),
        Size { width, height: 38. },
        Brush::Solid(0),
        0xffffffff,
    )
    .on_tap(label, move |context| {
        context.set(crate::model::section(), section)
    })
    .sized(width, 38.)
    .key(if featured {
        "discover".into()
    } else {
        format!("discover-{}", section.slug())
    });
    let mut content = row![Expanded::new(
        column![
            Text::new(context.translate(&heading))
                .size(24.)
                .color(0xffffffff),
            row![discover]
        ]
        .gap(24.)
    )]
    .align(Align::Center)
    .gap(24.)
    .padding(if size.width < 670. {
        Insets::all(18.)
    } else {
        Insets {
            left: 48.,
            right: 60.,
            top: 44.,
            bottom: 56.,
        }
    });

    if size.width >= 670. {
        for entry in picks {
            let tile = panel(
                row![package_icon(art, entry, 48.)].padding(Insets::all(8.)),
                Size {
                    width: 64.,
                    height: 64.,
                },
                Brush::Solid(0xffffffff),
                0,
            );
            let art = art.clone();
            let entry = entry.clone();
            let label = entry.name.clone();
            let key = if featured {
                format!("banner-{}", entry.id)
            } else {
                format!("banner-{}-{}", section.slug(), entry.id)
            };
            content = content.child(
                tile.on_tap(label, move |ctx| open(ctx, &entry, &art))
                    .sized(64., 64.)
                    .key(key),
            );
        }
    }
    panel(
        content,
        size,
        Brush::Linear {
            start: Point::new(0., 0.),
            end: Point::new(size.width as f64, 0.),
            colors,
        },
        0x00000000,
    )
}

fn open(context: &mut EventContext, entry: &Entry, art: &Rc<Art>) {
    context.set(selected(), Some(entry.id.clone()));
    if context.read(live()) {
        context.set(
            app_details(entry.id.clone()),
            AsyncValue::Data(entry.clone()),
        );
    }
    let entry = entry.clone();
    let art = art.clone();
    context.push(move || {
        let details = Widget::consumer(Details(entry.id.clone(), art.clone()));
        let mut scope = syna_flutters::ProviderScope::new(details);
        if entry.icon == "libreoffice-main" {
            scope = scope.override_with(previews(), art.gallery.clone());
        }
        scope.into()
    });
    context.focus_after_build("back")
}

fn explore(
    context: &BuildContext,
    reference: &ProviderRef,
    art: &Rc<Art>,
    page: Section,
    term: String,
    entries: Vec<Entry>,
    size: Size,
) -> Widget {
    let lanes = if size.width > 1000. {
        3
    } else if size.width >= 670. {
        2
    } else {
        1
    };
    let width = (size.width + GAP) / lanes as f32 - GAP;
    let mut scroll = with_notice(CustomScrollView::new(size).gap(GAP), context, reference);

    let is_live = reference.watch(live());
    let mut entries = entries;
    let empty = entries.is_empty();
    if page == Section::Explore && term.is_empty() {
        let picks: Vec<_> = if is_live && size.width >= 670. {
            entries.drain(..entries.len().min(3)).collect()
        } else {
            // Compact layouts keep the banner apps reachable in the grid.
            entries.iter().take(3).cloned().collect()
        };
        let height = if size.width >= 670. { 242. } else { 144. };
        // The shell already provides 34 px below the header. Scroll the
        // remaining space with the banner, matching the 56 px top inset.
        scroll = scroll.sliver(SliverToBoxAdapter::new(22., column![]));
        let featured = art.clone();
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            height + 28.,
            LayoutBuilder::new(move |context, bounds| {
                let slot = bounds.max();
                banner(
                    context,
                    &featured,
                    Size { height, ..slot },
                    &picks,
                    Section::Featured,
                )
            }),
        ));
    } else if term.is_empty() {
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            60.,
            heading(section_name(context, page)),
        ));
    } else {
        if reference.watch(live()) && !term.is_empty() {
            let matches = reference.watch(suggestions());
            if !matches.is_empty() {
                let icons = art.clone();
                let count = matches.len();
                scroll = scroll.sliver(SliverList::builder(count, 48., move |i| {
                    let item = matches[i].clone();
                    let art = icons.clone();
                    let name = item.name.clone();
                    Widget::from(
                        row![
                            package_icon(&art, &item, 30.),
                            Expanded::new(Text::new(&name)),
                            small(item.format())
                        ]
                        .gap(12.)
                        .align(Align::Center)
                        .padding(Insets::all(6.)),
                    )
                    .on_tap(name, move |ctx| {
                        ctx.set(suggesting(), false);
                        open(ctx, &item, &art);
                    })
                    .key(format!("suggestion-{i}"))
                }));
            }
        }
        if is_live {
            scroll = search_filters(scroll, context, reference, size.width);
        } else {
            scroll = scroll.sliver(SliverToBoxAdapter::new(96., filter_bar(context, reference)));
        }
    }

    if is_live && BUNDLES[..4].contains(&page) {
        let keys: Vec<_> = entries
            .iter()
            .filter(|e| !e.installed && matches!(e.id, Package::Snap(_)))
            .map(|e| e.id.clone())
            .collect();
        if !keys.is_empty() {
            scroll = scroll.sliver(SliverToBoxAdapter::new(
                54.,
                row![
                    action(context.translate(&tr!("Install all")), true, move |ctx| {
                        review(ctx, Change::InstallBundle(keys.clone()), None)
                    })
                    .key("install-bundle")
                ],
            ));
        }
    }
    if page == Section::Games && term.is_empty() {
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            54.,
            row![link(
                context.translate(&tr!("External resources")),
                "external",
                Page::Tools,
                art
            )],
        ));
    }
    if page == Section::Games && term.is_empty() && is_live && !entries.is_empty() {
        let count = entries.len().min(10);
        let index = reference.watch(spotlight()) % count;
        let featured = entries[index].clone();
        let launch = featured.clone();
        let icons = art.clone();
        let title = featured.name.clone();
        let item = Widget::from(
            row![
                package_icon(art, &featured, 64.),
                Expanded::new(column![heading(&title), small(featured.summary)].gap(12.))
            ]
            .align(Align::Center)
            .gap(18.)
            .padding(Insets::all(8.)),
        )
        .on_tap(title, move |ctx| open(ctx, &launch, &icons))
        .key("featured-game");
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            156.,
            row![
                Widget::from(heading("‹"))
                    .sized(36., 36.)
                    .on_tap(context.translate(&tr!("Previous game")), move |ctx| ctx
                        .set(spotlight(), (index + count - 1) % count))
                    .key("previous-game"),
                Expanded::new(item),
                Widget::from(heading("›"))
                    .sized(36., 36.)
                    .on_tap(context.translate(&tr!("Next game")), move |ctx| ctx
                        .set(spotlight(), (index + 1) % count))
                    .key("next-game")
            ]
            .align(Align::Center)
            .gap(8.),
        ));
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            48.,
            heading(context.translate(&tr!("Top Rated"))),
        ));
        let chart = reference.watch(game_chart());
        match chart {
            Some(AsyncValue::Data(ranked)) => {
                if ranked.is_empty() {
                    scroll = scroll.sliver(SliverToBoxAdapter::new(
                        44.,
                        small(context.translate(&tr!("No apps found"))),
                    ));
                } else {
                    scroll = scroll.sliver(cards(
                        context,
                        art.clone(),
                        Some(Section::Games),
                        true,
                        true,
                        ranked,
                        (lanes, width),
                    ));
                }
            }
            Some(AsyncValue::Loading) => {
                scroll = scroll.sliver(SliverToBoxAdapter::new(
                    44.,
                    small(context.translate(&tr!("Loading…"))),
                ))
            }
            other => {
                let label = if let Some(AsyncValue::Error(message)) = other {
                    scroll = scroll.sliver(SliverToBoxAdapter::new(36., small(message)));
                    tr!("Retry")
                } else {
                    let disclosure = context.translate(&tr!(
                        "Loading Ubuntu ratings sends a hash of your username and machine ID to ratings.ubuntu.com."
                    ));
                    scroll = scroll.sliver(SliverToBoxAdapter::new(56., small(disclosure)));
                    tr!("Load ratings")
                };
                scroll = scroll.sliver(SliverToBoxAdapter::new(
                    52.,
                    row![
                        action(context.translate(&label), false, |ctx| ctx
                            .set(request_chart(), true))
                        .key("game-ratings")
                    ],
                ));
            }
        }
        let featured: Vec<_> = ["steam", "discord", "mc-installer", "0ad"]
            .into_iter()
            .filter_map(|name| {
                entries
                    .iter()
                    .find(|e| matches!(&e.id,Package::Snap(id) if id==name))
                    .cloned()
            })
            .collect();
        if !featured.is_empty() {
            scroll = scroll.sliver(SliverToBoxAdapter::new(
                48.,
                heading(context.translate(&tr!("Featured Titles"))),
            ));
            scroll = scroll.sliver(cards(
                context,
                art.clone(),
                Some(Section::Featured),
                true,
                true,
                featured,
                (lanes, width),
            ));
        }
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            48.,
            heading(context.translate(&tr!("App Bundles"))),
        ));
        let bundles: Vec<_> = BUNDLES
            .iter()
            .map(|&s| (s, section_name(context, s)))
            .collect();
        scroll = scroll.sliver(SliverGrid::builder(
            bundles.len(),
            lanes,
            64.,
            move |index| {
                let (section, label) = bundles[index].clone();
                action(label, false, move |ctx| {
                    ctx.set(crate::model::section(), section)
                })
                .key(format!("bundle-{}", section.slug()))
            },
        ));
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            48.,
            heading(context.translate(&tr!("All games"))),
        ));
    }
    if empty {
        let status = if (!term.is_empty() || reference.watch(live()))
            && matches!(reference.watch(search_request()), AsyncValue::Loading)
        {
            tr!("Loading…")
        } else {
            tr!("No apps found")
        };
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            54.,
            Text::new(context.translate(&status)),
        ));
    }

    let art = art.clone();
    let term_is_empty = term.is_empty();
    scroll = scroll.sliver(cards(
        context,
        art.clone(),
        None,
        is_live,
        term_is_empty,
        entries,
        (lanes, width),
    ));
    if page == Section::Explore && term_is_empty {
        for section in DISCOVERY {
            if section == Section::Development {
                scroll = scroll.sliver(SliverToBoxAdapter::new(
                    54.,
                    heading(context.translate(&tr!("Categories"))),
                ));
                let categories: Vec<_> = CATEGORIES
                    .iter()
                    .map(|&s| (s, section_name(context, s)))
                    .collect();
                scroll = scroll.sliver(SliverGrid::builder(
                    categories.len(),
                    lanes,
                    58.,
                    move |index| {
                        let (section, label) = categories[index].clone();
                        let key = section.slug();
                        Widget::from(
                            row![symbol("app-grid", 18, 0x55), Text::new(&label).size(15.)]
                                .gap(10.)
                                .align(Align::Center)
                                .padding(Insets::all(8.)),
                        )
                        .on_tap(label, move |ctx| ctx.set(crate::model::section(), section))
                        .key(format!("category-{key}"))
                    },
                ));
            }
            if !is_live {
                continue;
            }
            let mut list = reference.watch(feed(section));
            if list.is_empty() {
                continue;
            }
            scroll = scroll.sliver(SliverToBoxAdapter::new(56., column![]));
            if section == Section::Games {
                scroll = scroll.sliver(SliverToBoxAdapter::new(
                    54.,
                    heading(context.translate(&tr!("Everything for your game night"))),
                ));
                list.truncate(4);
            } else {
                let picks: Vec<_> = if size.width >= 670. {
                    list.drain(..list.len().min(3)).collect()
                } else {
                    vec![]
                };
                let height = if size.width >= 670. { 242. } else { 144. };
                scroll = scroll.sliver(SliverToBoxAdapter::new(
                    height + 28.,
                    banner(context, &art, Size { height, ..size }, &picks, section),
                ));
                list.truncate(6);
            }
            scroll = scroll.sliver(cards(
                context,
                art.clone(),
                Some(section),
                true,
                true,
                list,
                (lanes, width),
            ));
        }
    }
    Widget::from(scroll).key(if term.is_empty() {
        format!("explore-{page:?}")
    } else {
        "results".into()
    })
}

fn cards(
    context: &BuildContext,
    art: Rc<Art>,
    source: Option<Section>,
    is_live: bool,
    term_is_empty: bool,
    entries: Vec<Entry>,
    (lanes, width): (usize, f32),
) -> syna_flutters::Sliver {
    let good = context.translate(&tr!("Good"));
    let height = if width < 355. { 184. } else { 164. };
    let art_for_cards = art.clone();
    let labels = context.clone();
    let entries = Rc::new(entries);
    let keys = entries.clone();

    SliverGrid::builder(entries.len(), lanes, height + GAP, move |index| {
        let entry = entries[index].clone();
        let name = &entry.name;
        let mut label = labels.translate(&tr!("View details · {name}"));
        if is_live || !term_is_empty {
            label.push_str(&format!(" · {}", entry.format()));
        }
        let art = art_for_cards.clone();
        let body = if is_live && term_is_empty {
            let mut publisher = row![small(&entry.publisher)].gap(4.).align(Align::Center);
            label.push_str(&format!(". {}. {}", entry.publisher, entry.summary));
            if let Some((glyph, color, status)) = match entry.validation.as_deref() {
                Some("verified") => Some(("✔", 0x008613ff, tr!("Verified publisher"))),
                Some("starred") => Some(("★", 0xff9500ff, tr!("Starred publisher"))),
                _ => None,
            } {
                publisher = publisher.child(
                    panel(
                        row![
                            spacer(),
                            Text::new(glyph).size(10.).color(0xffffffff),
                            spacer()
                        ]
                        .align(Align::Center),
                        Size {
                            width: 14.,
                            height: 14.,
                        },
                        Brush::Solid(color),
                        0,
                    )
                    .sized(14., 14.),
                );
                label.push_str(&format!(". {}", labels.translate(&status)));
            }
            column![
                column![Text::new(&entry.name).size(16.), publisher].gap(8.),
                Text::new(&entry.summary).size(14.66).color(0x424242ff)
            ]
            .gap(22.)
            .padding(Insets {
                top: 10.,
                ..Insets::all(0.)
            })
        } else {
            let count = entry.size.saturating_add(42);
            column![
                Text::new(&entry.name).size(17.),
                small(format!("{}  ·  {}", entry.publisher, entry.format())),
                Text::new(&entry.summary).size(15.),
                spacer(),
                if is_live {
                    small(entry.version.clone()).into()
                } else {
                    Widget::from(
                        row![
                            Text::new(&good).size(13.).color(0x16772aff),
                            small(labels.translate(&tr!("{count} votes")))
                        ]
                        .gap(10.),
                    )
                }
            ]
            .gap(6.)
        };
        let card = row![package_icon(&art, &entry, 56.), Expanded::new(body)]
            .gap(16.)
            .align(Align::Start)
            .padding(Insets::all(16.));
        panel(
            card,
            Size { width, height },
            Brush::Solid(art.colors.panel),
            0xd6d6d6ff,
        )
        .on_tap(label, move |context| open(context, &entry, &art))
    })
    .keyed(move |index| {
        if let Some(source) = source {
            format!("{}-{}", source.slug(), keys[index].id)
        } else {
            format!("open-{}", keys[index].id)
        }
    })
}

fn change_filter(context: &mut EventContext, mutate: impl FnOnce(&mut Filters)) {
    let mut state = context.read(filters());
    mutate(&mut state);
    context.set(filters(), state);
}

fn search_filters(
    mut scroll: CustomScrollView,
    context: &BuildContext,
    reference: &ProviderRef,
    width: f32,
) -> CustomScrollView {
    use SearchOrder::*;
    let filter = reference.watch(filters());
    let formats = [tr!("All"), tr!("Snap"), tr!("Deb")];
    let orders = [
        (Relevance, tr!("Relevance")),
        (Name, tr!("Alphabetical (A to Z)")),
        (NameDescending, tr!("Alphabetical (Z to A)")),
        (Smallest, tr!("Size (Smallest to largest)")),
        (Largest, tr!("Size (Largest to smallest)")),
    ];
    let order = orders
        .iter()
        .find(|(order, _)| *order == filter.search_order)
        .unwrap();
    let controls = row![
        select_control(
            FilterMenu::Format,
            context.translate(&formats[filter.format]),
            82.
        ),
        select_control(FilterMenu::Order, context.translate(&order.1), 224.)
    ]
    .gap(8.);
    let title = heading(context.translate(&tr!("Search results")));
    scroll = if width >= 550. {
        scroll.sliver(SliverToBoxAdapter::new(
            68.,
            row![Expanded::new(title), controls].align(Align::Center),
        ))
    } else {
        scroll.sliver(SliverToBoxAdapter::new(
            96.,
            column![title, controls].gap(10.),
        ))
    };
    if let Some(menu) = reference.watch(open_filter()) {
        let count = if menu == FilterMenu::Order {
            orders.len()
        } else {
            formats.len()
        };
        for index in 0..count {
            let label = context.translate(if menu == FilterMenu::Order {
                &orders[index].1
            } else {
                &formats[index]
            });
            let order = orders[index].0;
            let choice = action(label, false, move |ctx| {
                change_filter(ctx, |state| match menu {
                    FilterMenu::Format => state.format = index,
                    FilterMenu::Order => state.search_order = order,
                });
                ctx.set(open_filter(), None);
                ctx.focus_after_build(if menu == FilterMenu::Order {
                    "sort"
                } else {
                    "format"
                });
            })
            .key(format!("search-choice-{index}"));
            scroll = scroll.sliver(SliverToBoxAdapter::new(42., row![spacer(), choice]));
        }
    }
    scroll
}

fn filter_bar(context: &BuildContext, reference: &ProviderRef) -> Widget {
    let filter = reference.watch(filters());
    let format = action(
        ["All", "Snap", "Deb"][filter.format].into(),
        false,
        |context| change_filter(context, |state| state.format = (state.format + 1) % 3),
    )
    .key("format");

    let sort = action(
        if filter.reverse { "Z → A" } else { "A → Z" }.into(),
        false,
        |context| change_filter(context, |state| state.reverse = !state.reverse),
    )
    .key("sort");

    // Yaru actions specify their preferred dimensions through FlexItem.
    let controls = Layout::new(Wrap {
        gap: 8.,
        run_gap: 6.,
        ..Default::default()
    })
    .child(column![format])
    .child(column![sort]);
    let title = heading(context.translate(&tr!("Search results")));
    Layout::new(OverflowBar {
        gap: 12.,
        overflow_gap: 6.,
        ..Default::default()
    })
    .child(title)
    .child(controls)
    .into()
}

#[derive(Clone, Copy, PartialEq)]
enum FilterMenu {
    Format,
    Order,
}

#[syna_providers::provider(keep_alive)]
fn open_filter(_reference: &ProviderRef) -> Option<FilterMenu> {
    None
}

fn select_control(menu: FilterMenu, label: String, width: f32) -> Widget {
    let key = match menu {
        FilterMenu::Format => "format",
        FilterMenu::Order => "sort",
    };
    panel(
        row![
            Expanded::new(Text::new(&label).size(14.66)),
            symbol("pan-down", 16, 0x66)
        ]
        .gap(4.)
        .align(Align::Center)
        .padding(Insets {
            left: 16.,
            right: 14.,
            ..Default::default()
        }),
        Size { width, height: 37. },
        Brush::Solid(0xffffffff),
        0xccccccff,
    )
    .on_tap(label, move |ctx| {
        let next = (ctx.read(open_filter()) != Some(menu)).then_some(menu);
        ctx.set(open_filter(), next);
    })
    .sized(width, 37.)
    .key(key)
}

fn system_switch(label: String, enabled: bool, accent: u32) -> Widget {
    use syna::paint::{Layer, Rect, Shape};
    let x = if enabled { 25. } else { 3. };
    let switch = Widget::from(column![])
        .painted([
            Layer::Fill {
                shape: Shape::Rounded {
                    rect: Rect::new(0., 0., 48., 26.),
                    radius: 13.,
                },
                brush: Brush::Solid(if enabled { accent } else { 0xccccccff }),
            },
            Layer::Fill {
                shape: Shape::Rounded {
                    rect: Rect::new(x, 3., x + 20., 23.),
                    radius: 10.,
                },
                brush: Brush::Solid(0xffffffff),
            },
        ])
        .sized(48., 26.);
    Widget::from(
        row![Text::new(&label).size(14.66), switch]
            .gap(10.)
            .align(Align::Center),
    )
    .on_tap(label, |ctx| {
        ctx.set(open_filter(), None);
        change_filter(ctx, |state| state.system = !state.system);
    })
    .sized(187., 38.)
    .key("system")
}

fn installed_filters(
    mut scroll: CustomScrollView,
    context: &BuildContext,
    reference: &ProviderRef,
    width: f32,
) -> CustomScrollView {
    use InstalledOrder::*;
    let orders = [
        (Name, tr!("Alphabetical (A to Z)")),
        (NameDescending, tr!("Alphabetical (Z to A)")),
        (Oldest, tr!("Least recently updated")),
        (Newest, tr!("Most recently updated")),
        (Smallest, tr!("Size (Smallest to largest)")),
        (Largest, tr!("Size (Largest to smallest)")),
    ];
    let filter = reference.watch(filters());
    let formats = [tr!("All"), tr!("Snap"), tr!("Deb")];
    let search = panel(
        row![
            symbol("magnifying-glass", 16, 0x88),
            Expanded::new(
                TextField::new(tr!("Search installed…"), filter.term)
                    .on_changed(|ctx, value| {
                        ctx.set(open_filter(), None);
                        change_filter(ctx, |s| s.term = value)
                    })
                    .key("installed-search")
            )
        ]
        .gap(8.)
        .align(Align::Center)
        .padding(Insets {
            left: 8.,
            right: 8.,
            top: 2.,
            bottom: 2.,
        }),
        Size {
            width: 179.,
            height: 38.,
        },
        Brush::Solid(0xffffffff),
        0xccccccff,
    )
    .sized(179., 38.);
    let package_type = Widget::from(
        row![
            Text::new(context.translate(&tr!("Package type"))).size(14.66),
            select_control(
                FilterMenu::Format,
                context.translate(&formats[filter.format]),
                78.
            )
        ]
        .gap(8.)
        .align(Align::Center),
    )
    .sized(186., 38.);
    let system = system_switch(
        context.translate(&tr!("Show system snaps")),
        filter.system,
        reference.watch(suggested_color()),
    );
    let order = orders
        .iter()
        .find(|(order, _)| *order == filter.installed_order)
        .unwrap();
    let sort = Widget::from(
        row![
            Text::new(context.translate(&tr!("Sort by"))).size(14.66),
            select_control(FilterMenu::Order, context.translate(&order.1), 194.)
        ]
        .gap(8.)
        .align(Align::Center),
    )
    .sized(254., 38.);
    let gap = if width >= 848. {
        ((width - 806.) / 3.).floor()
    } else {
        12.
    };
    let mut runs = 1;
    let mut used = 0.;
    let mut bar = Layout::new(Wrap {
        gap,
        run_gap: 8.,
        ..Default::default()
    });
    for (control, w) in [
        (search, 179.),
        (package_type, 186.),
        (system, 187.),
        (sort, 254.),
    ] {
        if used > 0. && used + w > width + 0.01 {
            runs += 1;
            used = 0.;
        }
        used += w + gap;
        bar = bar.child(column![control]);
    }
    scroll = scroll.sliver(SliverToBoxAdapter::new(38. + (runs - 1) as f32 * 46., bar));
    if let Some(menu) = reference.watch(open_filter()) {
        let options: Vec<_> = match menu {
            FilterMenu::Format => formats.into_iter().map(|message| (None, message)).collect(),
            FilterMenu::Order => orders
                .into_iter()
                .map(|(order, message)| (Some(order), message))
                .collect(),
        };
        let mut choices = column![];
        let height = options.len() as f32 * 36.;
        let menu_width = width.min(248.);
        for (index, (order, message)) in options.into_iter().enumerate() {
            let label = context.translate(&message);
            let selected = order.map_or(filter.format == index, |value| {
                value == filter.installed_order
            });
            let choice = Widget::from(
                row![Text::new(&label).size(14.66)]
                    .padding(Insets {
                        left: 14.,
                        ..Default::default()
                    })
                    .align(Align::Center),
            )
            .background(if selected { 0xeeeeeeff } else { 0xffffffff })
            .on_tap(label, move |ctx| {
                change_filter(ctx, |s| {
                    if let Some(value) = order {
                        s.installed_order = value
                    } else {
                        s.format = index
                    }
                });
                ctx.set(open_filter(), None);
                ctx.focus_after_build(if order.is_some() { "sort" } else { "format" });
            })
            .sized(menu_width, 36.)
            .key(format!("choice-{index}"));
            choices = choices.child(choice);
        }
        let offset = if menu == FilterMenu::Order {
            width - menu_width
        } else if width >= 848. {
            179. + gap + 108.
        } else {
            0.
        };
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            height,
            row![choices].padding(Insets {
                left: offset,
                ..Default::default()
            }),
        ));
    }
    scroll.sliver(SliverToBoxAdapter::new(24., column![]))
}

fn updated_label(context: &BuildContext, timestamp: Option<i64>) -> String {
    let Some(timestamp) = timestamp else {
        return String::new();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = now.saturating_sub(timestamp).max(0) / 86400;
    let weeks = days / 7;
    let months = days * 100 / 3042;
    let years = days / 365;
    context.translate(&match days {
        1 => tr!("Updated 1 day ago"),
        0..7 => tr!("Updated {days} days ago"),
        7..14 => tr!("Updated 1 week ago"),
        14..35 => tr!("Updated {weeks} weeks ago"),
        _ if months == 1 => tr!("Updated 1 month ago"),
        _ if months < 12 => tr!("Updated {months} months ago"),
        _ if years == 1 => tr!("Updated 1 year ago"),
        _ => tr!("Updated {years} years ago"),
    })
}

fn job_action(
    context: &BuildContext,
    id: Operation,
    job: Job,
    label: String,
    callback: impl Fn(&mut EventContext) + 'static,
) -> Widget {
    match job {
        Job::Running(current, progress) if current == id => action(
            context.translate(&tr!("Cancel · {progress}%")),
            false,
            callback,
        ),
        Job::Running(..) => small(context.translate(&tr!("Busy"))).into(),
        Job::Failed(current) if current == id => {
            action(context.translate(&tr!("Failed · Retry")), true, callback)
        }
        _ => action(label, true, callback),
    }
}

fn review(ctx: &mut EventContext, change: Change, page: Option<Page>) {
    if !ctx.read(live()) || ctx.read(transaction()).is_some() {
        return;
    }
    ctx.set(affected_page(), page);
    ctx.set(
        transaction(),
        Some(Transaction {
            change,
            stage: Stage::Prepare,
        }),
    );
    ctx.push(|| Widget::consumer(Review));
    ctx.focus_after_build("cancel-change");
}

struct Review;
impl ConsumerWidget for Review {
    fn build(&self, context: &BuildContext, reference: &ProviderRef) -> Widget {
        let Some(tx) = reference.watch(transaction()) else {
            return column![].into();
        };
        let title = context.translate(&match &tx.change {
            Change::Driver(action, name, _) => match action {
                DriverAction::Install => tr!("Install {name}"),
                DriverAction::Switch => tr!("Switch to {name}"),
                DriverAction::Update => tr!("Update {name}"),
                DriverAction::Remove => tr!("Uninstall {name}"),
            },
            Change::Install(..) | Change::Classic(..) => tr!("Install"),
            Change::InstallBundle(_) => tr!("Install all"),
            Change::LocalDeb(_) => tr!("Install local package"),
            Change::Remove(_) => tr!("Uninstall"),
            Change::Refresh(_) => tr!("Update"),
        });
        let busy = matches!(
            tx.stage,
            Stage::Preparing | Stage::Running(_) | Stage::Cancelling
        );
        let done = matches!(tx.stage, Stage::Complete | Stage::Failed(_));
        let cancel = action(
            context.translate(&if done { tr!("Close") } else { tr!("Cancel") }),
            false,
            move |ctx| {
                if busy {
                    if let Some(mut tx) = ctx.read(transaction()) {
                        tx.stage = Stage::Cancelling;
                        ctx.set(transaction(), Some(tx));
                    }
                } else {
                    ctx.set(transaction(), None);
                    ctx.set(affected_page(), None);
                    ctx.pop();
                }
            },
        )
        .key("cancel-change");
        let mut controls = row![cancel].gap(12.);
        let width = (context.viewport.width - 64.).max(1.);
        let mut scroll = CustomScrollView::new(Size {
            width,
            height: (context.viewport.height - 190.).max(1.),
        })
        .gap(8.);
        let mut lines = vec![];
        match &tx.stage {
            Stage::Prepare | Stage::Preparing => {
                lines.push(context.translate(&tr!("Checking package changes…")))
            }
            Stage::Review(plan) => {
                if matches!(tx.change, Change::LocalDeb(_)) {
                    lines
                        .push(context.translate(&tr!(
                            "Only install local packages from sources you trust."
                        )));
                }
                if matches!(tx.change, Change::Classic(..)) {
                    lines.push(context.translate(&tr!("This classic Snap has full access to your system. Only install it if you trust the publisher.")));
                }
                if matches!(tx.change, Change::Driver(DriverAction::Switch, ..)) {
                    lines.push(context.translate(&tr!("Switching driver branches may affect stability. Check the packages that will be removed.")));
                }
                lines.extend(plan.iter().cloned());
                let mut approved = tx.clone();
                approved.stage = Stage::Apply(plan.clone());
                controls = controls.child(
                    action(title.clone(), true, move |ctx| {
                        ctx.set(transaction(), Some(approved.clone()));
                        ctx.focus_after_build("cancel-change");
                    })
                    .key("confirm-change"),
                );
            }
            Stage::Apply(_) => lines.push(context.translate(&tr!("Starting…"))),
            Stage::Running(progress) => {
                lines.push(context.translate(&tr!("Applying changes… {progress}")))
            }
            Stage::Cancelling => lines.push(context.translate(&tr!("Cancelling…"))),
            Stage::Complete => {
                lines.push(context.translate(&tr!("Changes complete")));
                if matches!(tx.change, Change::Driver(..)) {
                    lines.push(
                        context
                            .translate(&tr!("Restart your computer to finish changing drivers.")),
                    );
                }
            }
            Stage::Failed(error) => {
                lines.push(error.clone());
                let mut retry = tx.clone();
                retry.stage = Stage::Prepare;
                controls = controls.child(
                    action(context.translate(&tr!("Retry")), true, move |ctx| {
                        ctx.set(transaction(), Some(retry.clone()));
                        ctx.focus_after_build("cancel-change");
                    })
                    .key("retry-change"),
                );
            }
        }
        for item in lines {
            for line in item.lines() {
                let height = 28. * (line.chars().count() as f32 * 10. / width).ceil().max(1.);
                scroll = scroll.sliver(SliverToBoxAdapter::new(height, Text::new(line)));
            }
        }
        let header = title_bar(context, reference, row![spacer()].into());
        column![
            header.fixed(44.),
            Widget::from(
                column![
                    heading(title),
                    Expanded::new(Widget::from(scroll).key("change-plan")),
                    controls
                ]
                .gap(12.)
                .padding(Insets::all(32.))
            )
            .flex(syna::FlexItem::weighted(1.))
        ]
        .into()
    }
}

fn request_update(ctx: &mut EventContext) {
    if ctx.read(live()) {
        let keys = ctx
            .read(pending_updates())
            .into_iter()
            .map(|u| u.entry.id)
            .collect();
        review(ctx, Change::Refresh(keys), None);
    } else {
        toggle(ctx, &Operation::UpdateAll);
    }
}
fn manage_button(
    label: String,
    icon: Option<&'static str>,
    width: f32,
    accent: Option<u32>,
    callback: impl Fn(&mut EventContext) + 'static,
) -> Widget {
    let primary = accent.is_some();
    let ink = if primary { 0xffffffff } else { 0x393939ff };
    let mut line = row![spacer()].align(Align::Center).gap(8.);
    if let Some(name) = icon {
        line = line.child(symbol(name, 20, if primary { 255 } else { 60 }));
    }
    let line = line
        .child(Text::new(&label).size(14.66).color(ink))
        .child(spacer());
    panel(
        line,
        Size { width, height: 37. },
        Brush::Solid(accent.unwrap_or(0xffffffff)),
        accent.unwrap_or(0xccccccff),
    )
    .on_tap(label, callback)
    .sized(width, 37.)
}

// Each virtualized row owns its bottom divider. Only the outside corners
// of the group are rounded, even when the first row scrolls offscreen.
fn grouped_row(line: Widget, size: Size, first: bool, last: bool) -> Widget {
    use syna::paint::{Layer, PathEl::*, Shape};
    let (left, right, top, bottom) = (0.5, size.width as f64 - 0.5, 0.5, size.height as f64 - 0.5);
    let mut path = vec![MoveTo((left, if first { 8. } else { 0. }).into())];
    if first {
        path.extend([
            QuadTo((left, top).into(), (8., top).into()),
            LineTo((right - 8., top).into()),
            QuadTo((right, top).into(), (right, 8.).into()),
        ]);
    } else {
        path.push(MoveTo((right, 0.).into()));
    }
    if last {
        path.extend([
            LineTo((right, bottom - 8.).into()),
            QuadTo((right, bottom).into(), (right - 8., bottom).into()),
            LineTo((8., bottom).into()),
            QuadTo((left, bottom).into(), (left, bottom - 8.).into()),
        ]);
    } else {
        path.extend([
            LineTo((right, bottom).into()),
            LineTo((left, bottom).into()),
        ]);
    }
    path.push(LineTo((left, if first { 8. } else { 0. }).into()));
    line.painted([Layer::Stroke {
        shape: Shape::Path(path.into()),
        brush: Brush::Solid(0xccccccff),
        width: 1.,
    }])
}

fn manage_icon(art: &Art, entry: &Entry) -> Widget {
    if entry.image.is_some() || entry.icon != "packages-app" {
        return package_icon(art, entry, 40.);
    }
    use syna::paint::{Layer, PathEl::*, Rect, Shape};
    Widget::from(column![])
        .painted([
            Layer::Fill {
                shape: Shape::Rounded {
                    rect: Rect::new(0., 0., 40., 40.),
                    radius: 20.,
                },
                brush: Brush::Solid(0xc8c8c8ff),
            },
            Layer::Fill {
                shape: Shape::Path(
                    [
                        MoveTo((0.4, 24.).into()),
                        LineTo((39.5, 15.5).into()),
                        LineTo((10., 37.3).into()),
                        QuadTo((2.5, 33.).into(), (0.4, 24.).into()),
                        ClosePath,
                    ]
                    .into(),
                ),
                brush: Brush::Solid(0xedededff),
            },
            Layer::Fill {
                shape: Shape::Path(
                    [
                        MoveTo((10., 37.3).into()),
                        LineTo((39.5, 15.5).into()),
                        LineTo((21., 40.).into()),
                        QuadTo((15., 40.).into(), (10., 37.3).into()),
                        ClosePath,
                    ]
                    .into(),
                ),
                brush: Brush::Solid(0xdadadaff),
            },
        ])
        .sized(40., 40.)
}

fn manage_details(art: Rc<Art>, entry: &Entry, target: Option<&str>, compact: bool) -> Widget {
    let mut version = String::new();
    if matches!(entry.id, Package::Snap(_)) && !entry.channel.is_empty() {
        version.push_str(&entry.channel);
        version.push_str("  ");
    }
    version.push_str(&entry.version);
    if let Some(target) = target {
        version.push_str(" → ");
        version.push_str(target);
    }
    if compact
        && entry.installed_bytes.is_some()
        && (target.is_none() || matches!(entry.id, Package::Snap(_)))
    {
        version.push_str(&format!("  ·  {}", entry.size_label()));
    }
    let title = if !compact && target.is_none() && entry.name.chars().count() > 23 {
        format!("{}…", entry.name.chars().take(21).collect::<String>())
    } else {
        entry.name.clone()
    };
    let prefix = if target.is_some() {
        "open-update"
    } else {
        "open"
    };
    let details = Widget::from(
        row![
            manage_icon(&art, entry),
            Expanded::new(
                column![
                    Text::new(title).size(14.66),
                    Text::new(version).size(12.).color(0x555555ff)
                ]
                .gap(4.)
            )
        ]
        .gap(12.)
        .align(Align::Center),
    );
    if entry.third_party {
        return details;
    }
    let app = entry.clone();
    details
        .on_tap(format!("{} · {}", entry.name, entry.format()), move |ctx| {
            open(ctx, &app, &art)
        })
        .key(format!("{prefix}-{}", entry.id))
}

fn manage(
    context: &BuildContext,
    reference: &ProviderRef,
    art: &Rc<Art>,
    entries: Vec<Entry>,
    size: Size,
) -> Widget {
    let pending = Rc::new(reference.watch(pending_updates()));
    let count = pending.len();
    let job = reference.watch(job());
    let is_live = reference.watch(live());
    let checking = reference.watch(checking());
    let check = manage_button(
        context.translate(&if checking {
            tr!("Checking…")
        } else {
            tr!("Check for updates")
        }),
        Some("sync"),
        180.,
        None,
        |context| {
            if context.read(live()) {
                context.set(check_updates(), true)
            } else {
                context.set(updates(), true)
            }
        },
    )
    .key("check");

    let title = Text::new(context.translate(&tr!("Updates available ({count})"))).size(16.);
    let update = if !is_live && job != Job::Idle {
        job_action(
            context,
            Operation::UpdateAll,
            job.clone(),
            context.translate(&tr!("Update all")),
            |ctx| toggle(ctx, &Operation::UpdateAll),
        )
    } else {
        manage_button(
            context.translate(&tr!("Update all")),
            Some("download"),
            127.,
            Some(reference.watch(suggested_color())),
            request_update,
        )
    }
    .key("update-all");
    let mut scroll = with_notice(CustomScrollView::new(size), context, reference)
        .sliver(SliverToBoxAdapter::new(28., column![]))
        .sliver(SliverToBoxAdapter::new(
            77.,
            Text::new(section_name(context, Section::Manage)).size(24.),
        ));
    let wide = size.width >= 556.;
    let stack = size.width < 317.;
    let (toolbar, height): (Widget, _) = if count == 0 {
        if size.width >= 395. {
            (
                row![Expanded::new(title), check]
                    .align(Align::Center)
                    .into(),
                37.,
            )
        } else {
            (column![title, check].gap(10.).into(), 70.)
        }
    } else if wide {
        (
            row![Expanded::new(title), check, update]
                .gap(10.)
                .align(Align::Center)
                .into(),
            37.,
        )
    } else if stack {
        (column![title, check, update].gap(10.).into(), 117.)
    } else {
        (
            column![title, row![check, update].gap(10.)].gap(10.).into(),
            70.,
        )
    };
    scroll = scroll
        .sliver(SliverToBoxAdapter::new(height, toolbar))
        .sliver(SliverToBoxAdapter::new(24., column![]));
    let report = reference.watch(offers());
    let errors = report
        .as_ref()
        .map(|r| r.errors.join(", "))
        .unwrap_or_default();
    let message = if !errors.is_empty() {
        Some(tr!("Could not check for updates from {errors}"))
    } else if count == 0 {
        Some(if checking || (is_live && report.is_none()) {
            tr!("Checking…")
        } else {
            tr!("No updates available. Your system is up to date.")
        })
    } else {
        None
    };
    if let Some(message) = message {
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            48.,
            small(context.translate(&message)),
        ));
    }
    if count > 0 {
        let keys = pending.clone();
        let icons = art.clone();
        let label = context.translate(&tr!("Update"));
        let height = if wide { 56. } else { 80. };
        scroll = scroll.sliver(
            SliverList::builder(count, height, move |index| {
                let item = &pending[index];
                let entry = &item.entry;
                let snap = matches!(entry.id, Package::Snap(_));
                let details = manage_details(icons.clone(), entry, Some(&item.target), !wide);
                let mut line = row![Expanded::new(details)].align(Align::Center).gap(12.);
                if wide {
                    let text = if snap {
                        entry.size_label()
                    } else {
                        String::new()
                    };
                    line = line.child(
                        Widget::from(row![spacer(), Text::new(text).size(14.66)].padding(Insets {
                            right: 112.,
                            bottom: 17.,
                            ..Default::default()
                        }))
                        .fixed(184.),
                    );
                }
                let package = entry.id.clone();
                let button = manage_button(label.clone(), None, 80., None, move |ctx| {
                    if ctx.read(live()) {
                        review(ctx, Change::Refresh(vec![package.clone()]), None)
                    } else {
                        request_update(ctx)
                    }
                })
                .key(format!("update-{}", entry.id));
                let line = line.child(button).padding(Insets {
                    left: 16.,
                    right: 16.,
                    top: 8.,
                    bottom: 8.,
                });
                grouped_row(
                    line.into(),
                    Size {
                        width: size.width,
                        height,
                    },
                    index == 0,
                    index + 1 == count,
                )
            })
            .keyed(move |index| format!("pending-{}", keys[index].entry.id)),
        );
    }
    let scroll = scroll
        .sliver(SliverToBoxAdapter::new(48., column![]))
        .sliver(SliverToBoxAdapter::new(
            40.,
            Text::new(context.translate(&tr!("Installed apps"))).size(16.),
        ));
    let mut scroll = installed_filters(scroll, context, reference, size.width);
    let art = art.clone();
    if entries.is_empty() {
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            48.,
            small(context.translate(&tr!("No apps found"))),
        ))
    }
    let remove = context.translate(&tr!("Uninstall"));
    let labels = context.clone();
    let entries = Rc::new(entries);
    let keys = entries.clone();
    let full = size.width >= 800.;
    let height = if full { 56. } else { 104. };

    scroll = scroll.sliver(
        SliverList::builder(entries.len(), height, move |index| {
            let entry = &entries[index];
            let operation = entry.operation();
            let id = entry.id.clone();
            let details = manage_details(art.clone(), entry, None, !full);
            let button = if is_live {
                let package = id.clone();
                manage_button(remove.clone(), None, 90., None, move |ctx| {
                    review(ctx, Change::Remove(package.clone()), None);
                })
            } else if job == Job::Idle {
                manage_button(remove.clone(), None, 90., None, move |context| {
                    toggle(context, &operation)
                })
            } else {
                job_action(
                    &labels,
                    operation.clone(),
                    job.clone(),
                    remove.clone(),
                    move |context| toggle(context, &operation),
                )
            }
            .key(format!("remove-{id}"));
            let mut actions = row![spacer()].align(Align::Center).gap(16.);
            if let Some(file) = entry.desktop_file.clone() {
                actions = actions.child(
                    manage_button(
                        labels.translate(&tr!("Open")),
                        None,
                        68.,
                        None,
                        move |ctx| ctx.set(launch_desktop(), Some(file.clone())),
                    )
                    .key(format!("launch-{id}")),
                );
            }
            let actions = actions.child(button);
            let date = updated_label(&labels, entry.updated_at);
            let line: Widget = if full {
                let width = (size.width - 316.) / 3.;
                let metadata = Widget::from(
                    row![
                        Widget::from(Text::new(date).size(14.66)).fixed(width),
                        spacer(),
                        Text::new(entry.size_label()).size(14.66)
                    ]
                    .padding(Insets {
                        right: width / 2. + 12.,
                        bottom: 17.,
                        ..Default::default()
                    }),
                )
                .fixed(width * 2. + 12.);
                row![
                    Expanded::new(details),
                    metadata,
                    Widget::from(actions).fixed(220.)
                ]
                .align(Align::Center)
                .padding(Insets {
                    left: 16.,
                    right: 16.,
                    top: 8.,
                    bottom: 8.,
                })
                .into()
            } else {
                column![
                    details.fixed(48.),
                    row![
                        Expanded::new(Text::new(date).size(12.)),
                        Widget::from(actions).fixed(195.)
                    ]
                    .align(Align::Center)
                ]
                .gap(3.)
                .padding(Insets {
                    left: 12.,
                    right: 12.,
                    top: 8.,
                    bottom: 8.,
                })
                .into()
            };
            grouped_row(
                line,
                Size {
                    width: size.width,
                    height,
                },
                index == 0,
                index + 1 == entries.len(),
            )
        })
        .keyed(move |index| keys[index].id.to_string()),
    );
    Widget::from(scroll).key("manage")
}

// The mock package backend supplies screenshots only to this details route.
#[syna_providers::provider]
fn previews(_reference: &ProviderRef) -> Vec<Bitmap> {
    Vec::new()
}

struct Install(Entry);

impl ConsumerWidget for Install {
    fn build(&self, context: &BuildContext, reference: &ProviderRef) -> Widget {
        let entry = &self.0;
        let operation = entry.operation();
        let wanted = operation.clone();
        let status = reference.select(job(), move |job| match job {
            Job::Running(other, _) if *other != wanted => Job::Running(other.clone(), 0),
            Job::Failed(other) if *other != wanted => Job::Idle,
            status => status.clone(),
        });
        job_action(
            context,
            operation.clone(),
            status,
            context.translate(&if entry.installed {
                tr!("Uninstall")
            } else {
                tr!("Install")
            }),
            move |context| toggle(context, &operation),
        )
        .key("install")
    }
}

fn product_sections(
    mut view: CustomScrollView,
    context: &BuildContext,
    reference: &ProviderRef,
    info: &Product,
    entry: &Entry,
    size: Size,
) -> CustomScrollView {
    if !info.snap_id.is_empty() {
        let request = |label, key, kind: RatingRequest| {
            action(context.translate(&label), false, move |ctx| {
                ctx.set(rating_request(), Some(kind.clone()))
            })
            .key(key)
        };
        match reference.watch(votes()) {
            None => {
                let disclosure = context.translate(&tr!(
                    "Loading Ubuntu ratings sends a hash of your username and machine ID to ratings.ubuntu.com."
                ));
                view = view.sliver(SliverToBoxAdapter::new(54., small(disclosure)));
                view = view.sliver(SliverToBoxAdapter::new(
                    56.,
                    row![request(
                        tr!("Load ratings"),
                        "ratings",
                        RatingRequest::Fetch
                    )],
                ));
            }
            Some(AsyncValue::Loading) => {
                view = view.sliver(SliverToBoxAdapter::new(
                    50.,
                    small(context.translate(&tr!("Loading…"))),
                ))
            }
            Some(AsyncValue::Error(error)) => {
                view = view.sliver(SliverToBoxAdapter::new(
                    60.,
                    row![
                        Expanded::new(small(error)),
                        request(tr!("Retry"), "ratings", RatingRequest::Fetch)
                    ],
                ))
            }
            Some(AsyncValue::Data(rating)) => {
                let band = context.translate(&match rating.band {
                    0 => tr!("Very good"),
                    1 => tr!("Good"),
                    2 => tr!("Neutral"),
                    3 => tr!("Poor"),
                    4 => tr!("Very poor"),
                    _ => tr!("Insufficient votes"),
                });
                let count = rating.count;
                view = view.sliver(SliverToBoxAdapter::new(
                    40.,
                    heading(context.translate(&tr!("{band} · {count} votes"))),
                ));
                if entry.installed && info.revision.is_some() {
                    if let Some(up) = rating.previous {
                        view = view.sliver(SliverToBoxAdapter::new(
                            40.,
                            small(context.translate(&if up {
                                tr!("You recommend this version")
                            } else {
                                tr!("You do not recommend this version")
                            })),
                        ));
                    } else {
                        view = view.sliver(SliverToBoxAdapter::new(
                            56.,
                            row![
                                request(tr!("Recommend"), "recommend", RatingRequest::Vote(true)),
                                request(
                                    tr!("Do not recommend"),
                                    "reject",
                                    RatingRequest::Vote(false)
                                )
                            ]
                            .gap(10.),
                        ));
                    }
                }
                let confirm = reference.watch(confirm_delete());
                let button = if confirm {
                    row![
                        request(
                            tr!("Delete all my ratings"),
                            "confirm-delete",
                            RatingRequest::Delete
                        ),
                        action(context.translate(&tr!("Cancel")), false, |ctx| ctx
                            .set(confirm_delete(), false))
                    ]
                    .gap(8.)
                } else {
                    row![
                        action(context.translate(&tr!("Delete ratings…")), false, |ctx| {
                            ctx.set(confirm_delete(), true)
                        })
                        .key("delete-ratings")
                    ]
                };
                view = view.sliver(SliverToBoxAdapter::new(54., button));
            }
        }
    }
    if !info.description.trim().is_empty() {
        view = view.sliver(SliverToBoxAdapter::new(
            40.,
            heading(context.translate(&tr!("Description"))),
        ));
        for line in info.description.lines() {
            let lines = (line.chars().count() as f32 * 8.5 / size.width)
                .ceil()
                .max(1.);
            view = view.sliver(SliverToBoxAdapter::new(
                22. * lines,
                Text::new(line).size(14.66),
            ));
        }
    }
    if !info.license.is_empty() {
        let license = &info.license;
        view = view.sliver(SliverToBoxAdapter::new(
            50.,
            small(context.translate(&tr!("License · {license}"))),
        ));
    }
    if info.website.starts_with("https://") {
        let url = info.website.clone();
        view = view.sliver(SliverToBoxAdapter::new(
            56.,
            row![
                action(context.translate(&tr!("Website")), false, move |ctx| ctx
                    .set(destination(), Some(url.clone())))
                .key("website")
            ],
        ));
    }
    view
}

#[syna_providers::provider(keep_alive)]
pub fn confirm_delete(_reference: &ProviderRef) -> bool {
    false
}

pub struct Details(pub Package, pub Rc<Art>);

impl ConsumerWidget for Details {
    fn build(&self, context: &BuildContext, reference: &ProviderRef) -> Widget {
        let id = self.0.clone();
        let art = &self.1;
        let dimensions = Dimensions::new(context.viewport);
        let size = dimensions.content;
        let back = action(context.translate(&tr!("Back")), false, back).key("back");
        let body = match reference.watch(app_details(id.clone())) {
            AsyncValue::Loading => {
                Widget::from(Text::new(context.translate(&tr!("Loading…")))).key("loading")
            }
            AsyncValue::Error(_) => column![
                heading(context.translate(&tr!("Could not load app details"))),
                row![
                    action(
                        context.translate(&tr!("Retry loading app details")),
                        true,
                        move |context| {
                            context.invalidate(app_details(id.clone()));
                            if context.read(live()) {
                                reload(context)
                            }
                            context.focus_after_build("back")
                        }
                    )
                    .key("retry")
                ]
            ]
            .gap(20.)
            .into(),
            AsyncValue::Data(entry) => {
                let bitmap = entry
                    .image
                    .clone()
                    .unwrap_or_else(|| art.icons.get(entry.icon));
                let category = section_name(context, entry.category);
                let accent = art.colors.accent;
                let title_entry = entry.clone();
                let title = SliverPersistentHeader::pinned(54., 108., move |geometry| {
                    let fraction = (geometry.extent - 54.) / 54.;
                    let edge = 36. + 52. * fraction;
                    let mut lines =
                        column![Text::new(&title_entry.name).size(19. + 9. * fraction)].gap(6.);
                    if geometry.extent >= 78. {
                        lines = lines.child(small(&title_entry.publisher));
                    }
                    if geometry.extent >= 100. {
                        lines = lines.child(Text::new(category.clone()).color(accent));
                    }
                    Widget::from(
                        row![
                            Image::bitmap(bitmap.clone()).sized(edge, edge),
                            Expanded::new(lines)
                        ]
                        .align(Align::Center)
                        .gap(20.),
                    )
                    .key("details-title")
                });

                let is_live = reference.watch(live());
                let info = reference
                    .watch(product())
                    .filter(|(key, _)| key == &entry.id)
                    .map(|(_, info)| info)
                    .unwrap_or_default();
                let index = reference.watch(channel(entry.id.clone()));
                let release = info.channels.get(index).cloned();
                let install = if is_live {
                    let chosen = release.as_ref().map(|(channel, _)| channel.clone());
                    let key = entry.id.clone();
                    let installed = entry.installed;
                    let classic = info.classic;
                    action(
                        context.translate(&if installed {
                            tr!("Uninstall")
                        } else {
                            tr!("Install")
                        }),
                        !installed,
                        move |ctx| {
                            let change = if installed {
                                Change::Remove(key.clone())
                            } else if classic {
                                Change::Classic(key.clone(), chosen.clone())
                            } else {
                                Change::Install(key.clone(), chosen.clone())
                            };
                            review(ctx, change, None);
                        },
                    )
                    .key("install")
                } else {
                    Widget::consumer(Install(entry.clone()))
                };
                let mut actions = row![install].align(Align::Center).gap(12.);
                if is_live
                    && !entry.installed
                    && let Some((name, _)) = &release
                {
                    let key = entry.id.clone();
                    let len = info.channels.len();
                    actions = actions.child(
                        action(name.clone(), false, move |ctx| {
                            ctx.set(channel(key.clone()), (index + 1) % len)
                        })
                        .key("channel"),
                    );
                }
                if is_live
                    && entry.installed
                    && reference
                        .watch(pending_updates())
                        .iter()
                        .any(|u| u.entry.id == entry.id)
                {
                    let key = entry.id.clone();
                    actions = actions.child(
                        action(context.translate(&tr!("Update")), true, move |ctx| {
                            review(ctx, Change::Refresh(vec![key.clone()]), None)
                        })
                        .key("detail-update"),
                    );
                }
                if !is_live && entry.format() == "Snap" {
                    let selected = reference.watch(channel(id.clone()));
                    actions = actions.child(
                        action(
                            format!(
                                "Channel · {}",
                                ["stable", "candidate", "beta", "edge"][selected]
                            ),
                            false,
                            move |context| context.set(channel(id.clone()), (selected + 1) % 4),
                        )
                        .key("channel"),
                    )
                }

                let metadata = column![
                    row![
                        Expanded::new(column![
                            small(context.translate(&tr!("Download size"))),
                            Text::new(if entry.size == 0 {
                                "—".into()
                            } else {
                                format!("{} MB", entry.size)
                            })
                        ]),
                        Expanded::new(column![
                            small(context.translate(&tr!("Package type"))),
                            Text::new(entry.format())
                        ]),
                        Expanded::new(column![
                            small(context.translate(&tr!("Version"))),
                            Text::new(
                                release
                                    .as_ref()
                                    .filter(|_| !entry.installed)
                                    .map_or(&entry.version, |(_, v)| v)
                            )
                        ])
                    ]
                    .gap(12.),
                    Text::new(&entry.summary)
                ]
                .gap(18.);
                let actions = Widget::from(actions).flow(syna::Flow::new(
                    1.,
                    syna::animation::Timing::millis(180),
                    |progress, index, _, slot| {
                        let distance = slot.size.height.min(32.) * (1. + index as f32 * 0.25);
                        syna::paint::Affine::translate((f64::from(distance * (1. - progress)), 0.))
                    },
                ));
                let mut view = CustomScrollView::new(size)
                    .sliver(title)
                    .sliver(SliverToBoxAdapter::new(62., actions))
                    .sliver(SliverPadding::wrap(
                        syna::viewport::Padding {
                            before: 8.,
                            after: 8.,
                            ..Default::default()
                        },
                        SliverToBoxAdapter::new(104., metadata),
                    ));
                if is_live {
                    let installed = reference.watch(inventory());
                    if let Some(path) = installed
                        .iter()
                        .find(|row| row.id == entry.id)
                        .and_then(|row| row.desktop_file.clone())
                    {
                        view = view.sliver(SliverToBoxAdapter::new(
                            50.,
                            row![
                                action(context.translate(&tr!("Open")), false, move |ctx| ctx
                                    .set(launch_desktop(), Some(path.clone())))
                                .key("open-installed")
                            ],
                        ));
                    }
                    if let Some(other) = reference.watch(alternate()).or_else(|| {
                        let key = match &entry.id {
                            Package::Snap(name) => Package::Deb(name.clone()),
                            Package::Deb(name) => Package::Snap(name.clone()),
                        };
                        reference
                            .watch(catalog())
                            .into_iter()
                            .chain(installed)
                            .find(|row| row.id == key)
                    }) {
                        let label = other.format().to_owned();
                        let route = self.0.clone();
                        view = view.sliver(SliverToBoxAdapter::new(
                            56.,
                            row![
                                small(context.translate(&tr!("Package type"))),
                                action(label, false, move |ctx| ctx.set(
                                    app_details(route.clone()),
                                    AsyncValue::Data(other.clone())
                                ))
                                .key("switch-format")
                            ]
                            .gap(10.)
                            .align(Align::Center),
                        ));
                    }
                }
                let gallery = if is_live {
                    info.images.clone()
                } else {
                    reference.watch(previews())
                };
                if !gallery.is_empty() {
                    // Virtual slivers need the stride before mounting their children.
                    let tile = FractionallySizedBox {
                        width: Some(0.84),
                        height: None,
                    }
                    .child_bounds(BoxConstraints::loose(size));
                    let width = tile.max().width.min(648.);
                    let height = AspectRatio(4. / 3.)
                        .resolve(
                            BoxConstraints::default().tighten(Some(width), None),
                            Size::default(),
                        )
                        .height;
                    let label = context.translate(&tr!("Screenshots"));
                    view = view.sliver(SliverFillRemaining::builder(height, move |geometry| {
                        let breadth = geometry.constraints.cross;
                        let gap = 12_f32.min(breadth * 0.04);
                        let side = ((breadth - width) * 0.5 - gap).max(1.);
                        let carousel = syna::viewport::Carousel::weighted(
                            breadth,
                            gap,
                            gallery.len(),
                            side,
                            width.max(side),
                        );
                        let images = gallery.clone();
                        CarouselView::builder(
                            Size {
                                width: breadth,
                                height: geometry.extent,
                            },
                            carousel,
                            label.clone(),
                            move |index| {
                                if is_live {
                                    format!("Screenshot {}", index + 1)
                                } else {
                                    ["Writer", "Calc", "Impress"][index].into()
                                }
                            },
                            move |index| {
                                // Reveal a slice of each neighbor without shrinking
                                // its whole screenshot to the width of the margin.
                                let canvas = Size {
                                    width,
                                    height: geometry.extent,
                                };
                                Widget::from(
                                    Layout::new(syna::FittedBox::new(BoxFit::None).source(canvas))
                                        .child(
                                            Image::fitted(images[index].clone(), BoxFit::Contain)
                                                .key(format!("preview-{index}")),
                                        ),
                                )
                                .key(format!("slide-{index}"))
                            },
                        )
                        .key("gallery")
                    }));
                }
                if is_live {
                    view = product_sections(view, context, reference, &info, &entry, size);
                }
                Widget::from(view).key("details")
            }
        };
        shell(
            art,
            &dimensions,
            rail(
                context,
                reference,
                art,
                &dimensions,
                reference.watch(section()),
                true,
            ),
            title_bar(
                context,
                reference,
                row![back]
                    .padding(Insets::all(4.))
                    .align(Align::Center)
                    .into(),
            ),
            body,
        )
    }
}

fn with_notice(
    scroll: CustomScrollView,
    context: &BuildContext,
    reference: &ProviderRef,
) -> CustomScrollView {
    let warning = reference.watch(notice());
    if warning.is_empty() {
        return scroll;
    }
    scroll.sliver(SliverToBoxAdapter::new(
        80.,
        row![
            Expanded::new(small(warning)),
            action(context.translate(&tr!("Retry")), false, reload).key("retry-catalog")
        ]
        .align(Align::Center),
    ))
}

fn reload(context: &mut EventContext) {
    let n = context.read(refresh());
    context.set(refresh(), n + 1);
    context.set(notice(), String::new());
}

fn back(context: &mut EventContext) {
    context.set(selected(), None);
    if context.read(direct()).is_some() || context.read(landing()) {
        context.set(direct(), None);
        context.set(landing(), false);
        context.focus_after_build("search");
    } else {
        context.pop();
    }
}

fn link(label: String, key: &str, page: Page, art: &Rc<Art>) -> Widget {
    let art = art.clone();
    action(label, false, move |ctx| {
        ctx.set(inspect(), Some(page.clone()));
        let art = art.clone();
        let page = page.clone();
        ctx.push(move || Widget::consumer(Auxiliary(page.clone(), art.clone())));
        ctx.focus_after_build("back");
    })
    .key(key)
}

fn addons(context: &BuildContext, reference: &ProviderRef, art: &Rc<Art>, size: Size) -> Widget {
    let mut scroll = with_notice(CustomScrollView::new(size).gap(12.), context, reference).sliver(
        SliverToBoxAdapter::new(44., heading(context.translate(&tr!("Add-ons")))),
    );
    let choices = [
        (
            "drivers",
            context.translate(&tr!("Additional drivers")),
            context.translate(&tr!("Review drivers for your hardware")),
            Some(Page::Drivers),
        ),
        (
            "media",
            context.translate(&tr!("Media support")),
            context.translate(&tr!("Play additional audio and video formats")),
            Some(Page::Media),
        ),
        (
            "firmware",
            context.translate(&tr!("Firmware Updater")),
            context.translate(&tr!("Check for device firmware updates")),
            None,
        ),
    ];
    for (key, title, description, page) in choices {
        let button = if let Some(page) = page {
            link(title, key, page, art)
        } else if reference.watch(live()) {
            action(title, false, |ctx| {
                ctx.set(destination(), Some("firmware-updater".into()))
            })
            .key(key)
        } else {
            small(format!(
                "{title} · {}",
                context.translate(&tr!("Unavailable"))
            ))
            .into()
        };
        let content = row![
            icon(
                art,
                if key == "media" {
                    "system-component-codecs"
                } else {
                    "system-component-driver"
                },
                40.
            ),
            Expanded::new(column![row![button], small(description)].gap(8.))
        ]
        .align(Align::Center)
        .gap(14.)
        .padding(Insets::all(14.));
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            120.,
            panel(
                content,
                Size {
                    width: size.width,
                    height: 108.,
                },
                Brush::Solid(art.colors.panel),
                0xddddddff,
            ),
        ));
    }
    scroll.into()
}

struct Auxiliary(Page, Rc<Art>);

impl ConsumerWidget for Auxiliary {
    fn build(&self, context: &BuildContext, reference: &ProviderRef) -> Widget {
        let d = Dimensions::new(context.viewport);
        let title = context.translate(&match &self.0 {
            Page::Drivers => tr!("Additional drivers"),
            Page::Media => tr!("Media support"),
            Page::Tools => tr!("External resources"),
            Page::Local(_) => tr!("Local Debian package"),
            Page::Codecs(_) => tr!("Multimedia codecs"),
        });
        let header = row![
            action(context.translate(&tr!("Back")), false, back).key("back"),
            Expanded::new(heading(title))
        ]
        .align(Align::Center)
        .gap(15.)
        .padding(Insets::all(4.));
        let mut scroll = with_notice(
            CustomScrollView::new(d.content).gap(10.),
            context,
            reference,
        );
        if let Page::Tools = &self.0 {
            scroll = scroll.sliver(SliverToBoxAdapter::new(
                66.,
                Text::new(context.translate(&tr!(
                    "These third-party gaming resources open in your browser."
                ))),
            ));
            for (name, url) in TOOLS {
                let button = if reference.watch(live()) {
                    action(context.translate(&tr!("Open")), false, move |ctx| {
                        ctx.set(destination(), Some(url.into()))
                    })
                    .key(format!("tool-{name}"))
                } else {
                    small(context.translate(&tr!("Unavailable"))).into()
                };
                let tile = row![
                    icon(&self.1, "games-app", 36.),
                    Expanded::new(Text::new(name)),
                    button
                ]
                .align(Align::Center)
                .gap(12.)
                .padding(Insets::all(12.));
                scroll = scroll.sliver(SliverToBoxAdapter::new(
                    80.,
                    panel(
                        tile,
                        Size {
                            width: d.content.width,
                            height: 70.,
                        },
                        Brush::Solid(self.1.colors.panel),
                        0xddddddff,
                    ),
                ));
            }
        } else {
            if let Page::Codecs(items) = &self.0 {
                for (name, _) in items {
                    scroll = scroll.sliver(SliverToBoxAdapter::new(44., Text::new(name)));
                }
            }
            match reference.watch(inspection(self.0.clone())) {
                AsyncValue::Loading => {
                    scroll = scroll.sliver(SliverToBoxAdapter::new(
                        52.,
                        Text::new(context.translate(&tr!("Loading…"))),
                    ))
                }
                AsyncValue::Error(error) => {
                    let page = self.0.clone();
                    let retry = action(context.translate(&tr!("Retry")), false, move |ctx| {
                        ctx.set(inspect(), Some(page.clone()))
                    })
                    .key("retry-inspection");
                    scroll = scroll.sliver(SliverToBoxAdapter::new(
                        96.,
                        column![Text::new(error), row![retry]].gap(12.),
                    ));
                }
                AsyncValue::Data(Inspection { text, changes }) => {
                    if text.trim().is_empty() {
                        let empty = context.translate(&match self.0 {
                            Page::Drivers => tr!("No additional drivers found"),
                            Page::Codecs(_) => tr!("No compatible codecs found"),
                            _ => tr!("No packages found"),
                        });
                        scroll = scroll.sliver(SliverToBoxAdapter::new(
                            56.,
                            Widget::from(Text::new(empty)).key("empty"),
                        ));
                    } else {
                        for line in text.lines().filter(|s| !s.trim().is_empty()) {
                            let lines = (line.chars().count() as f32 * 10. / d.content.width)
                                .ceil()
                                .max(1.);
                            scroll = scroll
                                .sliver(SliverToBoxAdapter::new(26. * lines, Text::new(line)));
                        }
                    }
                    if reference.watch(live()) {
                        for (index, change) in changes.into_iter().enumerate() {
                            let label = match &change {
                                Change::Driver(action, name, _) => {
                                    context.translate(&match action {
                                        DriverAction::Install => tr!("Install {name}"),
                                        DriverAction::Switch => tr!("Switch to {name}"),
                                        DriverAction::Update => tr!("Update {name}"),
                                        DriverAction::Remove => tr!("Uninstall {name}"),
                                    })
                                }
                                Change::LocalDeb(_) => context.translate(&tr!("Install")),
                                Change::Remove(_) => context.translate(&tr!("Uninstall")),
                                Change::Install(Package::Deb(name), _) => {
                                    context.translate(&tr!("Install {name}"))
                                }
                                _ => continue,
                            };
                            let page = self.0.clone();
                            scroll = scroll.sliver(SliverToBoxAdapter::new(
                                48.,
                                row![
                                    action(label, true, move |ctx| review(
                                        ctx,
                                        change.clone(),
                                        Some(page.clone())
                                    ))
                                    .key(format!("install-option-{index}"))
                                ],
                            ));
                        }
                    }
                }
            }
        }
        shell(
            &self.1,
            &d,
            rail(
                context,
                reference,
                &self.1,
                &d,
                reference.watch(section()),
                true,
            ),
            title_bar(context, reference, header.into()),
            Widget::from(scroll).key("auxiliary"),
        )
    }
}

// Destinations from Ubuntu App Center games_page_external_tools.dart.
const TOOLS: [(&str, &str); 11] = [
    ("ProtonDB", "https://protondb.com"),
    ("Bottles", "https://usebottles.com"),
    ("Wine", "https://www.winehq.org/"),
    ("Lutris", "https://lutris.net/"),
    ("GameMode", "https://github.com/FeralInteractive/gamemode"),
    ("MangoHUD", "https://github.com/flightlessmango/MangoHud"),
    ("AreWeAntiCheatYet?", "https://areweanticheatyet.com/"),
    ("Unreal Engine", "https://www.unrealengine.com/"),
    ("Unity Engine", "https://unity.com/"),
    ("GamingOnLinux", "https://www.gamingonlinux.com/"),
    (
        "Proton GE",
        "https://github.com/GloriousEggroll/proton-ge-custom",
    ),
];
