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
    syna_yaru::{Icons, action, navigation_tile, panel},
};

pub struct Art {
    pub icons: Icons,
    pub gallery: Vec<Bitmap>,
    pub colors: syna::Colors,
}

pub struct Store(pub Rc<Art>);

const GAP: f32 = 14.;

fn spacer() -> Expanded {
    Expanded::new(column![])
}

fn heading(title: impl Into<String>) -> Text {
    Text::new(title).size(20.)
}

fn small(label: impl Into<String>) -> Text {
    Text::new(label).size(14.).color(0x646464ff)
}

fn icon(art: &Art, name: &str, size: f32) -> Widget {
    Image::bitmap(art.icons.get(name)).sized(size, size)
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
        About => tr!("About"),
    })
}

struct Dimensions {
    rail: f32,
    content: Size,
    inset: f32,
    compact: bool,
}

impl Dimensions {
    fn new(view: Size) -> Self {
        let compact = view.width < 800.;
        let rail = if compact { 58. } else { 210. };
        let available = (view.width - rail).max(0.);
        let width = (available - 32.).clamp(1., 850.);
        Self {
            rail,
            compact,
            content: Size {
                width,
                height: (view.height - 78.).max(1.),
            },
            inset: (available - width).max(0.) / 2.,
        }
    }
}

fn rail(
    context: &BuildContext,
    art: &Art,
    dimensions: &Dimensions,
    current: Section,
    detail: bool,
) -> Widget {
    use Section::*;
    let tile = |section, icon: &str| {
        navigation_tile(
            &art.icons,
            icon,
            section_name(context, section),
            section == current,
            dimensions.compact,
            move |context| {
                if detail {
                    context.pop();
                    context.set(selected(), None);
                }
                let reset = context.read(search_reset());
                context.set(search_reset(), reset + 1);
                context.set(query(), String::new());
                context.set(crate::model::section(), section);
                context.focus_after_build(format!("tab-{section:?}"));
            },
        )
        .key(format!("tab-{section:?}"))
    };

    let title = if dimensions.compact {
        icon(art, "app-center", 28.)
    } else {
        Text::new(context.translate(&tr!("App Center")))
            .size(16.)
            .into()
    };
    Widget::from(
        column![
            row![spacer(), title, spacer()].align(Align::Center).gap(2.),
            tile(Explore, "explore-symbolic"),
            tile(Featured, "non-starred-symbolic"),
            tile(Productivity, "applications-office-symbolic"),
            tile(Development, "applications-development-symbolic"),
            tile(Games, "applications-games-symbolic"),
            spacer(),
            tile(Manage, "view-list-symbolic"),
            tile(About, "help-about-symbolic")
        ]
        .gap(3.)
        .padding(Insets::all(7.)),
    )
    .background(art.colors.surface)
    .fixed(dimensions.rail)
}

fn shell(art: &Art, dimensions: &Dimensions, rail: Widget, header: Widget, page: Widget) -> Widget {
    let inset = dimensions.inset;
    let body = column![
        header.fixed(52.),
        Widget::from(column![Expanded::new(page)].padding(Insets {
            left: inset,
            right: inset,
            top: 26.,
            bottom: 0.
        }))
        .flex(syna::FlexItem::weighted(1.))
    ];
    Widget::from(row![rail, Expanded::new(body)]).background(art.colors.panel)
}

impl ConsumerWidget for Store {
    fn build(&self, context: &BuildContext, reference: &ProviderRef) -> Widget {
        let dimensions = Dimensions::new(context.viewport);
        let section = reference.watch(section());
        let term = reference.watch(query());
        let reset = reference.watch(search_reset());
        let entries = if term.is_empty() || section == Section::Manage {
            reference.watch(results())
        } else {
            match reference.watch(search_request()) {
                AsyncValue::Data(entries) => entries,
                _ => Vec::new(),
            }
        };
        let search = TextField::new(tr!("Search apps"), &term)
            .on_changed(|context, value| {
                context.set(query(), value);
                if matches!(
                    context.read(crate::model::section()),
                    Section::Manage | Section::About
                ) {
                    context.set(crate::model::section(), Section::Explore);
                    context.focus_after_build("search")
                }
            })
            .key("search");
        let width = dimensions.content.width.min(420.);
        let input = panel(
            row![
                icon(&self.0, "edit-find-symbolic", 17.),
                Expanded::new(search)
            ]
            .gap(8.)
            .align(Align::Center)
            .padding(Insets {
                left: 9.,
                right: 6.,
                top: 2.,
                bottom: 2.,
            }),
            Size { width, height: 42. },
            Brush::Solid(self.0.colors.panel),
            0xcacacaff,
        )
        .sized(width, 42.);
        let header = Widget::from(row![spacer(), input, spacer()].align(Align::Center))
            .key(format!("header-{reset}"));
        let body = match section {
            Section::Manage => manage(context, reference, &self.0, entries, dimensions.content),
            Section::About => column![
                heading(context.translate(&tr!("App Center"))),
                Text::new(context.translate(&tr!("Browse and manage applications on Ubuntu.")))
            ]
            .gap(16.)
            .into(),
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
        shell(
            &self.0,
            &dimensions,
            rail(context, &self.0, &dimensions, section, false),
            header,
            body,
        )
    }
}

fn banner(context: &BuildContext, art: &Art, size: Size) -> Widget {
    let mut content = row![Expanded::new(
        column![
            Text::new(context.translate(&tr!("Featured Snaps")))
                .size(24.)
                .color(0xffffffff),
            row![
                action(context.translate(&tr!("Discover more")), false, |context| {
                    context.set(section(), Section::Featured)
                })
                .key("discover")
            ]
        ]
        .gap(22.)
    )]
    .align(Align::Center)
    .gap(14.)
    .padding(Insets::all(if size.width < 500. { 18. } else { 44. }));

    if size.width >= 500. {
        for name in ["music-app", "games-app", "gallery-app"] {
            content = content.child(icon(art, name, 60.))
        }
    }
    panel(
        content,
        size,
        Brush::Linear {
            start: Point::new(0., 0.),
            end: Point::new(size.width as f64, size.height as f64),
            colors: [0x241350ff, 0x39de76ff],
        },
        0x00000000,
    )
}

fn open(context: &mut EventContext, entry: Entry, art: &Rc<Art>) {
    context.set(selected(), Some(entry.id));
    let art = art.clone();
    context.push(move || {
        let details = Widget::consumer(Details(entry.id, art.clone()));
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
    let lanes = if size.width >= 670. { 2 } else { 1 };
    let width = (size.width + GAP) / lanes as f32 - GAP;
    let mut scroll = CustomScrollView::new(size).gap(GAP);

    if page == Section::Explore && term.is_empty() {
        let height = if size.width > 670. { 240. } else { 144. };
        // The scroll run consumes one gap and the banner reserves the other.
        let featured = art.clone();
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            height + 2. * GAP,
            LayoutBuilder::new(move |context, bounds| {
                let slot = bounds.max();
                banner(
                    context,
                    &featured,
                    Size {
                        height: (slot.height - GAP).max(0.),
                        ..slot
                    },
                )
            }),
        ));
    } else if term.is_empty() {
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            60.,
            heading(section_name(context, page)),
        ));
    } else {
        scroll = scroll.sliver(SliverToBoxAdapter::new(
            96.,
            filter_bar(context, reference, false),
        ));
    }

    if entries.is_empty() {
        let status = if !term.is_empty()
            && matches!(reference.read(search_request()), AsyncValue::Loading)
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
    let good = context.translate(&tr!("Good"));
    let height = if width < 355. { 184. } else { 162. };
    let art_for_cards = art.clone();
    let labels = context.clone();
    let entries = Rc::new(entries);
    let keys = entries.clone();
    let title = context.translate(&tr!("Categories"));

    scroll = scroll.sliver(
        SliverGrid::builder(entries.len(), lanes, height + GAP, move |index| {
            let entry = entries[index];
            let name = entry.name;
            let label = labels.translate(&tr!("View details · {name}"));
            let art = art_for_cards.clone();
            let count = entry.size + 42;
            let body = column![
                Text::new(entry.name).size(17.),
                small(format!("{}  ·  {}", entry.publisher, entry.format())),
                Text::new(entry.summary).size(15.),
                spacer(),
                row![
                    Text::new(&good).size(13.).color(0x16772aff),
                    small(labels.translate(&tr!("{count} votes")))
                ]
                .gap(10.)
            ]
            .gap(6.);
            let card = row![icon(&art, entry.icon, 56.), Expanded::new(body)]
                .gap(16.)
                .align(Align::Start)
                .padding(Insets::all(16.));
            panel(
                card,
                Size { width, height },
                Brush::Solid(art.colors.panel),
                0xd6d6d6ff,
            )
            .on_tap(label, move |context| open(context, entry, &art))
        })
        .keyed(move |index| format!("open-{}", keys[index].id)),
    );

    if page == Section::Explore && term.is_empty() {
        let categories = [Section::Productivity, Section::Development, Section::Games]
            .map(|section| (section, section_name(context, section)));
        scroll = scroll
            .sliver(SliverToBoxAdapter::new(60., heading(title)))
            .sliver(SliverList::builder(categories.len(), 55., move |index| {
                let (category, label) = categories[index].clone();
                action(label, false, move |context| {
                    context.set(section(), category)
                })
            }));
    }
    Widget::from(scroll).key(if term.is_empty() {
        format!("explore-{page:?}")
    } else {
        "results".into()
    })
}

fn change_filter(context: &mut EventContext, mutate: impl FnOnce(&mut Filters)) {
    let mut state = context.read(filters());
    mutate(&mut state);
    context.set(filters(), state);
}

fn filter_bar(context: &BuildContext, reference: &ProviderRef, manage: bool) -> Widget {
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
    let mut controls = Layout::new(Wrap {
        gap: 8.,
        run_gap: 6.,
        ..Default::default()
    })
    .child(column![format])
    .child(column![sort]);
    let title: Widget = if manage {
        let system = action(
            context.translate(&if filter.system {
                tr!("System ●")
            } else {
                tr!("System ○")
            }),
            false,
            |context| change_filter(context, |state| state.system = !state.system),
        )
        .key("system");
        controls = controls.child(column![system]);
        column![
            TextField::new(tr!("Search installed apps"), filter.term)
                .on_changed(|context, value| change_filter(context, |state| state.term = value))
                .key("installed-search")
                .sized(240., 38.)
        ]
        .into()
    } else {
        heading(context.translate(&tr!("Search results"))).into()
    };

    Layout::new(OverflowBar {
        gap: 12.,
        overflow_gap: 6.,
        ..Default::default()
    })
    .child(title)
    .child(controls)
    .into()
}

fn job_action(
    context: &BuildContext,
    id: &'static str,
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
            action(context.translate(&tr!("Retry")), true, callback)
        }
        _ => action(label, true, callback),
    }
}

fn manage(
    context: &BuildContext,
    reference: &ProviderRef,
    art: &Rc<Art>,
    entries: Vec<Entry>,
    size: Size,
) -> Widget {
    let available = reference.watch(updates());
    let job = reference.watch(job());
    let update = if available {
        job_action(
            context,
            "updates",
            job,
            context.translate(&tr!("Update all")),
            move |context| {
                context.set(
                    crate::model::job(),
                    if matches!(job, Job::Running(..)) {
                        Job::Idle
                    } else {
                        Job::Running("updates", 0)
                    },
                )
            },
        )
    } else {
        small(context.translate(&tr!("Update all"))).into()
    };

    let check = action(
        context.translate(&tr!("Check for updates")),
        false,
        |context| context.set(updates(), true),
    )
    .key("check");

    let updates_header = column![
        heading(context.translate(&if available {
            tr!("Updates available (1)")
        } else {
            tr!("Updates available (0)")
        })),
        row![check, update.key("update-all")]
            .gap(10.)
            .align(Align::Center),
        small(context.translate(&if available {
            tr!("Music · Security update")
        } else {
            tr!("No updates available. Your system is up to date.")
        }))
    ]
    .gap(10.);

    let mut scroll = CustomScrollView::new(size)
        .gap(4.)
        .sliver(SliverToBoxAdapter::new(148., updates_header))
        .sliver(SliverToBoxAdapter::new(
            40.,
            heading(context.translate(&tr!("Installed apps"))),
        ))
        .sliver(SliverToBoxAdapter::new(
            126.,
            filter_bar(context, reference, true),
        ));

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

    scroll = scroll.sliver(
        SliverList::builder(entries.len(), 68., move |index| {
            let entry = entries[index];
            let art = art.clone();
            let details = Widget::from(
                row![
                    icon(&art, entry.icon, 34.),
                    Expanded::new(
                        column![
                            Text::new(entry.name),
                            small(format!("{} · {} MB", entry.format(), entry.size))
                        ]
                        .gap(4.)
                    )
                ]
                .gap(12.)
                .align(Align::Center),
            )
            .on_tap(
                format!("{} · {}", entry.name, entry.format()),
                move |context| open(context, entry, &art),
            )
            .key(format!("open-{}", entry.id));
            let button = if job == Job::Idle {
                action(remove.clone(), false, move |context| toggle(context, entry))
            } else {
                job_action(&labels, entry.id, job, remove.clone(), move |context| {
                    toggle(context, entry)
                })
            }
            .key(format!("remove-{}", entry.id));
            panel(
                row![Expanded::new(details), button]
                    .gap(10.)
                    .align(Align::Center)
                    .padding(Insets::all(8.)),
                Size {
                    width: size.width,
                    height: 64.,
                },
                Brush::Solid(0xffffffff),
                0xddddddff,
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
        let entry = self.0;
        let id = entry.id;
        let status = reference.select(job(), move |job| match *job {
            Job::Running(other, _) if other != id => Job::Running(other, 0),
            Job::Failed(other) if other != id => Job::Idle,
            status => status,
        });
        job_action(
            context,
            id,
            status,
            context.translate(&if entry.installed {
                tr!("Uninstall")
            } else {
                tr!("Install")
            }),
            move |context| toggle(context, entry),
        )
        .key("install")
    }
}

struct Details(&'static str, Rc<Art>);

impl ConsumerWidget for Details {
    fn build(&self, context: &BuildContext, reference: &ProviderRef) -> Widget {
        let id = self.0;
        let art = &self.1;
        let dimensions = Dimensions::new(context.viewport);
        let size = dimensions.content;
        let back = action(context.translate(&tr!("Back")), false, |context| {
            context.set(selected(), None);
            context.pop()
        })
        .key("back");
        let body = match reference.watch(app_details(id)) {
            AsyncValue::Loading => {
                Widget::from(Text::new(context.translate(&tr!("Loading…")))).key("loading")
            }
            AsyncValue::Error(_) => column![
                heading(context.translate(&tr!("Could not load app details"))),
                row![
                    action(context.translate(&tr!("Retry")), true, move |context| {
                        context.invalidate(app_details(id));
                        context.focus_after_build("back")
                    })
                    .key("retry")
                ]
            ]
            .gap(20.)
            .into(),
            AsyncValue::Data(entry) => {
                let bitmap = art.icons.get(entry.icon);
                let category = section_name(context, entry.category);
                let accent = art.colors.accent;
                let title = SliverPersistentHeader::pinned(54., 108., move |geometry| {
                    let fraction = (geometry.extent - 54.) / 54.;
                    let edge = 36. + 52. * fraction;
                    let mut lines =
                        column![Text::new(entry.name).size(19. + 9. * fraction)].gap(6.);
                    if geometry.extent >= 78. {
                        lines = lines.child(small(entry.publisher));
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

                let install = Widget::consumer(Install(entry));
                let mut actions = row![install].align(Align::Center).gap(12.);
                if entry.format() == "Snap" {
                    let selected = reference.watch(channel(id));
                    actions = actions.child(
                        action(
                            format!(
                                "Channel · {}",
                                ["stable", "candidate", "beta", "edge"][selected]
                            ),
                            false,
                            move |context| context.set(channel(id), (selected + 1) % 4),
                        )
                        .key("channel"),
                    )
                }

                let metadata = column![
                    row![
                        Expanded::new(column![
                            small(context.translate(&tr!("Download size"))),
                            Text::new(format!("{} MB", entry.size))
                        ]),
                        Expanded::new(column![
                            small(context.translate(&tr!("Package type"))),
                            Text::new(entry.format())
                        ]),
                        Expanded::new(column![
                            small(context.translate(&tr!("Version"))),
                            Text::new("25.8.2")
                        ])
                    ]
                    .gap(12.),
                    Text::new(entry.summary)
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
                let gallery = reference.watch(previews());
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
                            |index| ["Writer", "Calc", "Impress"][index].into(),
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
                Widget::from(view).key("details")
            }
        };
        shell(
            art,
            &dimensions,
            rail(context, art, &dimensions, reference.watch(section()), true),
            row![back]
                .padding(Insets::all(7.))
                .align(Align::Center)
                .into(),
            body,
        )
    }
}
