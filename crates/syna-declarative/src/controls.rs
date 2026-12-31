//! Construct keyed descriptions directly from data, without parsing source text.
use {
    crate::syntax::{Expr, Node, Property, Span},
    syna_widgets::form::Selection,
};

fn generated() -> Span {
    Span {
        bytes: 0..0,
        line: 1,
        column: 1,
    }
}

pub fn node(name: &str, key: &str) -> Node {
    let mut node = Node {
        name: name.into(),
        span: generated(),
        properties: vec![],
        children: vec![],
    };
    set(&mut node, "key", Expr::Text(key.into()));
    node
}

pub fn set(node: &mut Node, name: &str, value: Expr) {
    node.properties.push(Property {
        name: name.into(),
        span: generated(),
        value,
        value_span: generated(),
    })
}

pub fn group(key: &str, horizontal: bool, gap: f32) -> Node {
    let mut group = node(if horizontal { "row" } else { "column" }, key);
    set(&mut group, "gap", Expr::Number(gap));
    group
}

pub fn label(key: &str, text: Expr) -> Node {
    let mut label = node("label", key);
    set(&mut label, "text", text);
    label
}

pub fn button(key: &str, text: Expr, enabled: bool, command: &str) -> Node {
    let mut button = node("button", key);
    set(&mut button, "text", text);
    set(&mut button, "enabled", Expr::Bool(enabled));
    set(
        &mut button,
        "on click",
        Expr::Invoke(command.into(), vec![]),
    );
    button
}

/// Keep the original label separate from visual selection markers.
pub fn selection_button(
    key: &str,
    title: String,
    kind: Selection,
    selected: bool,
    command: &str,
) -> Node {
    let mut control = button(key, Expr::Text(title), true, command);
    let role = match kind {
        Selection::CheckBox => "checkbox",
        Selection::Radio => "radio",
        Selection::Tab => "tab",
        Selection::Chip => "chip",
        Selection::RadioChip => "radio-chip",
    };
    set(&mut control, "selection", Expr::Text(role.into()));
    set(&mut control, "selected", Expr::Bool(selected));
    control
}

pub fn field(key: &str, name: &str, multiline: bool) -> Node {
    let mut field = node("text-field", key);
    set(&mut field, "name", Expr::Text(name.into()));
    set(&mut field, "multiline", Expr::Bool(multiline));
    set(
        &mut field,
        "height",
        Expr::Number(if multiline { 96. } else { 36. }),
    );
    field
}

pub fn slider(
    key: &str,
    title: String,
    range: syna_widgets::form::Slider,
    value: f64,
    command: &str,
) -> Node {
    let mut row = group(key, true, 6.);
    row.children = vec![
        label("name", Expr::Text(title)),
        button("less", Expr::Text("−".into()), true, command),
        button("track", Expr::Text(range.track(value)), true, command),
        button("more", Expr::Text("+".into()), true, command),
        label("value", Expr::Text(format!("{value:.2}"))),
    ];
    row
}

pub fn tabs(
    key: &str,
    titles: Vec<String>,
    active: usize,
    content: Option<Node>,
    command: &str,
) -> Node {
    let mut layout = group(key, false, 8.);
    let mut headers = group("headers", true, 6.);
    for (index, title) in titles.into_iter().enumerate() {
        headers.children.push(selection_button(
            &index.to_string(),
            title,
            Selection::Tab,
            active == index,
            command,
        ));
    }
    layout.children.push(headers);
    layout.children.extend(content);
    layout
}

/// Choice buttons retain their original ordinal when filtering.
pub fn choices(
    key: &str,
    title: String,
    style: syna_widgets::form::Selection,
    filter: Option<&str>,
    options: Vec<(String, bool)>,
    command: &str,
) -> Node {
    let mut layout = group(
        key,
        matches!(style, Selection::Chip | Selection::RadioChip),
        6.,
    );
    if !title.is_empty() {
        layout.children.push(label("label", Expr::Text(title)))
    }
    if filter.is_some() {
        layout.children.push(field("filter", "Filter", false))
    }
    let query = filter.unwrap_or_default().to_lowercase();
    for (index, (name, selected)) in options.into_iter().enumerate() {
        if !query.is_empty() && !name.to_lowercase().contains(&query) {
            continue;
        }
        layout.children.push(selection_button(
            &index.to_string(),
            name,
            style,
            selected,
            command,
        ))
    }
    layout
}

pub fn labelled_field(key: &str, name: &str, hint: &str, multiline: bool) -> Node {
    let mut layout = group(key, false, 4.);
    if !name.is_empty() {
        layout
            .children
            .push(label("title", Expr::Text(name.into())))
    }
    if !hint.is_empty() {
        layout.children.push(label("hint", Expr::Text(hint.into())))
    }
    layout.children.push(field("input", name, multiline));
    layout
}

#[cfg(test)]
mod tests {
    use {
        crate::{Registry, syntax},
        core::time::Duration,
        std::sync::Arc,
        syna_a11y::{ROOT, Role, Window},
        syna_layout::Rect,
        syna_widgets::Ui,
    };

    #[test]
    fn bound_choice_publishes_changes_to_state_and_label() {
        let mut ui = Ui::default();
        let parent = ui.column();
        let selected = ui.world.signal(false);
        let title = ui.world.signal(String::from("First"));
        let mut registry = Registry::<()>::default();
        registry.input("option.selected", crate::Input::Bool(selected));
        registry.input("option.title", crate::Input::Text(title));
        let mut screen = Arc::new(registry).screen(parent);
        let document = syntax::parse(
            "test.syna",
            r#"button text=option.title selection="checkbox" selected=option.selected"#,
        )
        .unwrap();
        screen.reconcile(&mut ui, &document).unwrap();
        let mut window = Window::default();
        let owner = screen.entity(&[]).unwrap();
        for (active, title_text) in [(false, "First"), (true, "Second"), (false, "Second")] {
            ui.world.set_signal(selected, active).unwrap();
            ui.world.set_signal(title, title_text.into()).unwrap();
            screen.flush(&mut ui).unwrap();
            ui.update(Rect::default(), Duration::ZERO).unwrap();
            ui.accessibility(&mut window, "Test", screen.providers(&ui));
            let node = &window.nodes[&window.id(owner, ROOT).unwrap()];
            assert_eq!(node.label.as_deref(), Some(title_text));
            assert_eq!(node.checked, Some(active));
        }
    }

    #[test]
    fn retained_choice_can_change_roles_and_return_to_a_button() {
        let mut ui = Ui::default();
        let parent = ui.column();
        let registry = Arc::new(Registry::<()>::default());
        let mut screen = registry.screen(parent);
        let mut window = Window::default();
        let mut previous = None;
        for (properties, role, checked, selected) in [
            (
                "selection=\"checkbox\" selected=true",
                Role::CheckBox,
                Some(true),
                None,
            ),
            (
                "selection=\"radio-chip\" selected=false",
                Role::RadioButton,
                Some(false),
                None,
            ),
            (
                "selection=\"tab\" selected=true",
                Role::Tab,
                None,
                Some(true),
            ),
            ("", Role::Button, None, None),
        ] {
            let source = format!("button key=\"control\" text=\"Choice\" {properties}");
            let document = syntax::parse("test.syna", &source).unwrap();
            screen.reconcile(&mut ui, &document).unwrap();
            ui.update(Rect::default(), Duration::ZERO).unwrap();
            let owner = screen.entity(&[]).unwrap();
            ui.accessibility(&mut window, "Test", screen.providers(&ui));
            let id = window.id(owner, ROOT).unwrap();
            assert_eq!(*previous.get_or_insert(id), id);
            let node = &window.nodes[&id];
            assert_eq!(node.role, role);
            assert_eq!(node.label.as_deref(), Some("Choice"));
            assert_eq!(node.checked, checked);
            assert_eq!(node.selected, selected);
        }
    }
}
