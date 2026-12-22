//! Both designer forms expose the same named placeholders. Each XML file
//! owns the hierarchy, ordering, labels, accessibility names and spacing.
use {super::Binding, crate::syntax::Expr};

fn port(name: &str) -> Expr {
    Expr::Reference(name.into())
}

fn message(source: &str) -> Expr {
    Expr::Translate(source.into(), None)
}

fn choose(condition: Expr, yes: Expr, no: Expr) -> Expr {
    Expr::Choose(Box::new(condition), Box::new(yes), Box::new(no))
}

fn breakpoint(operator: &str, width: f32) -> Expr {
    Expr::Compare(
        operator.into(),
        Box::new(port("viewport.width")),
        Box::new(Expr::Number(width)),
    )
}

fn compact(small: f32, large: f32) -> Expr {
    choose(
        breakpoint("<", 560.),
        Expr::Number(small),
        Expr::Number(large),
    )
}

pub fn bind(mut bind: impl FnMut(&str, Binding)) {
    use Expr::Number;
    for (object, component) in [
        ("surface", "absolute"),
        ("pane", "stack"),
        ("tracks", "grid"),
        ("heading", "heading-button"),
        ("document", "markdown-view"),
        ("controls", "absolute"),
        ("search", "absolute"),
        ("divider", "absolute"),
    ] {
        bind(object, Binding::Component(component.into()));
    }
    for (object, size, edge, offset, width, command) in [
        ("theme", 15., "absolute.left", 14., 82., "theme"),
        ("type", 16., "absolute.left", 102., 48., "typography"),
        ("mode", 15., "absolute.right", 60., 76., "toggle"),
        ("top", 22., "absolute.right", 14., 40., "top"),
    ] {
        bind(object, Binding::Component("toolbar-button".into()));
        bind(object, Binding::Clicked(command.into()));
        for (name, value) in [
            ("size", size),
            (edge, offset),
            ("absolute.width", width),
            ("absolute.height", 40.),
            ("absolute.bottom", 14.),
        ] {
            bind(object, Binding::Property(name.into(), Number(value)));
        }
    }

    bind(
        "heading",
        Binding::Repeat {
            item: "heading".into(),
            collection: port("outline.visible"),
            key: port("heading.id"),
        },
    );
    bind("search", Binding::When(port("find.open")));
    for object in ["count", "editor"] {
        bind(
            object,
            Binding::When(Expr::Compare(
                "==".into(),
                Box::new(port("find.open")),
                Box::new(Expr::Bool(false)),
            )),
        );
    }

    let mut set =
        |object: &str, name: &str, value| bind(object, Binding::Property(name.into(), value));
    for (object, width) in [("pane", port("viewport.width")), ("divider", Number(8.))] {
        set(object, "absolute.width", width);
        set(object, "absolute.top", Number(0.));
        set(object, "absolute.bottom", Number(0.));
    }
    set("divider", "absolute.left", port("viewport.width"));
    set(
        "tracks",
        "columns",
        Expr::Tracks(vec![
            choose(breakpoint(">=", 740.), Number(224.), Number(0.)),
            Expr::Fraction(1.),
        ]),
    );
    set(
        "tracks",
        "rows",
        Expr::Tracks(vec![Expr::Fraction(1.), compact(110., 64.)]),
    );
    for (key, value) in [
        ("grid.row_span", 2.),
        ("top", 40.),
        ("left", 22.),
        ("right", 12.),
    ] {
        set("outline", key, Number(value));
    }
    set("heading", "text", port("heading.title"));
    set(
        "heading",
        "on click",
        Expr::Invoke("navigate".into(), vec![port("heading.id")]),
    );
    set("document", "grid.column", Number(1.));
    set("document", "source", port("initial.source"));
    set(
        "mode",
        "text",
        choose(port("document.editing"), message("View"), message("Edit")),
    );

    for object in ["status", "search"] {
        set(object, "absolute.left", compact(14., 154.));
        set(object, "absolute.right", compact(14., 154.));
        set(object, "absolute.bottom", compact(64., 10.));
        set(object, "absolute.height", Number(46.));
    }
    set("status", "center", Expr::Bool(true));
    set(
        "count",
        "text",
        Expr::Localized(
            "{count} words".into(),
            None,
            vec![("count".into(), port("document.words"))],
        ),
    );
    set(
        "editor",
        "text",
        Expr::Localized(
            "Last edited by {author}".into(),
            None,
            vec![
                ("author".into(), port("editor.name")),
                ("gender".into(), port("editor.gender")),
            ],
        ),
    );
    set(
        "caption",
        "text",
        choose(port("find.missed"), message("No match"), message("Find")),
    );
    set("caption", "absolute.left", Number(4.));
    set("caption", "absolute.top", Number(12.));
    set("caption", "absolute.width", Number(82.));
    set("find", "height", Number(30.));
    set("find", "absolute.left", Number(90.));
    set("find", "absolute.right", Number(4.));
    set("find", "absolute.top", Number(8.));
    set("find", "absolute.height", Number(30.));
}
