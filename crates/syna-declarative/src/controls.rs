//! Construct keyed descriptions directly from data, without parsing source text.
use crate::syntax::{Expr, Node, Property, Span};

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
    range: syna::widgets::form::Slider,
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
        let caption = syna::widgets::form::Selection::Tab.caption(&title, active == index);
        headers.children.push(button(
            &index.to_string(),
            Expr::Text(caption),
            true,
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
    style: syna::widgets::form::Selection,
    filter: Option<&str>,
    options: Vec<(String, bool)>,
    command: &str,
) -> Node {
    let mut layout = group(key, style == syna::widgets::form::Selection::Chip, 6.);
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
        let caption = style.caption(&name, selected);
        layout.children.push(button(
            &index.to_string(),
            Expr::Text(caption),
            true,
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
