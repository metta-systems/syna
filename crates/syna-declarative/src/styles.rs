//! Style declarations are metadata. They never create sibling slots or entities.
use {
    super::{
        syntax::{Diagnostic, Expr, Node, Property},
        template::{Fields, Resolver},
    },
    std::sync::Arc,
    syna_core::Entity,
    syna_style::{
        Color, Declarations, NamedState, Selector, Sheet, StateTransition, Style, Timing,
    },
    syna_widgets::Ui,
};

#[derive(Clone, Default)]
pub(super) struct Styling {
    pub class: Option<Arc<str>>,
    pub tooltip: Option<Expr>,
    pub scope: Option<Sheet>,
    pub local: Option<Declarations>,
}

impl Styling {
    pub fn apply(&self, ui: &mut Ui, root: Entity, old: &Self) {
        macro_rules! apply {
            ($field:ident, $property:expr) => {
                if self.$field != old.$field {
                    if let Some(value) = &self.$field {
                        ui.world.set_style(root, $property, value.clone()).unwrap();
                    } else if ui
                        .world
                        .resolve(root, $property)
                        .is_some_and(|resolved| resolved.source == syna_core::Source::Styled(root))
                    {
                        ui.world.clear(root, $property).unwrap();
                    }
                }
            };
        }
        if self.tooltip != old.tooltip {
            use syna_core::Tooltip;
            match &self.tooltip {
                Some(Expr::Text(text)) => ui.world.set(root, Tooltip::TEXT, text.clone()).unwrap(),
                Some(expr) => {
                    let message = super::template::message(expr);
                    ui.world
                        .bind(root, Tooltip::TEXT, move |context| {
                            let catalog =
                                context.property(root, syna_widgets::Localization::CATALOG)?;
                            match catalog {
                                Some(catalog) => catalog.format(&message),
                                None => message.english(),
                            }
                            .map_err(|error| context.fail(error))
                        })
                        .unwrap();
                }
                None => ui.world.clear(root, Tooltip::TEXT).unwrap(),
            }
        }
        apply!(class, Style::CLASS);
        apply!(scope, Style::SCOPE);
        apply!(local, Style::LOCAL);
    }
}

fn color(text: &str) -> Option<Color> {
    if let Some(hex) = text.strip_prefix('#') {
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            6 => Some(Color::Literal(value << 8 | 255)),
            8 => Some(Color::Literal(value)),
            _ => None,
        };
    }
    Color::token(text)
}

pub(super) fn declarations(file: &str, fields: &[Property]) -> Result<Declarations, Diagnostic> {
    let mut values = Declarations::default();
    let mut seen = std::collections::BTreeSet::new();
    for field in fields {
        let name = field.name.as_str();
        let error = |reason: &str| {
            Diagnostic::new(file, field.value_span.clone(), format!("{name}: {reason}"))
        };
        if !seen.insert(name) {
            return Err(error("duplicate style declaration"));
        }
        match (name, &field.value) {
            ("background" | "color", Expr::Text(text)) => {
                let color =
                    color(text).ok_or_else(|| error("expected theme token or #RRGGBB[AA]"))?;
                if name == "color" {
                    values.color = Some(color)
                } else {
                    values.background = Some(color)
                }
            }
            ("font-size", Expr::Number(size)) => values.font_size = Some(*size),
            ("opacity", Expr::Number(opacity)) => values.opacity = Some(*opacity),
            ("translate-y", Expr::Number(distance)) => values.translate_y = Some(*distance),
            ("transition", Expr::Text(value)) if value == "none" => {
                values.overlay(Declarations::no_motion())
            }
            _ if name.starts_with("animate.") => {
                let property = name.trim_start_matches("animate.");
                let timing = match property.trim_end_matches(".easing") {
                    "background" => &mut values.animate_background,
                    "opacity" => &mut values.animate_opacity,
                    "offset" => &mut values.animate_offset,
                    _ => return Err(error("expected background, offset or opacity")),
                };
                let timing = timing.get_or_insert_default();
                if name.ends_with(".easing") {
                    let Expr::Text(name) = &field.value else {
                        return Err(error("expected easing name"));
                    };
                    timing.easing =
                        syna_style::easing(name).ok_or_else(|| error("unsupported easing"))?;
                } else if let Expr::Number(duration) = field.value
                    && duration.fract() == 0.
                    && (0.0..=60000.).contains(&duration)
                {
                    timing.duration = Timing::millis(duration as u64).duration;
                } else {
                    return Err(error("expected integer milliseconds in 0..=60000"));
                }
            }
            _ => return Err(error("unsupported style declaration or value")),
        }
        if !values.valid() {
            return Err(error("value outside supported range"));
        }
    }
    for field in fields {
        if let Some(name) = field.name.strip_suffix(".easing")
            && !seen.contains(name)
        {
            return Err(Diagnostic::new(
                file,
                field.span.clone(),
                "animation requires a duration",
            ));
        }
    }
    Ok(values)
}

fn rule(file: &str, node: &Node) -> Result<(Selector, Declarations), Diagnostic> {
    if node.name != "style" {
        return Err(Diagnostic::new(
            file,
            node.span.clone(),
            "expected a style rule",
        ));
    }
    let mut selector = Selector::default();
    let mut fields = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for field in &node.properties {
        let error = |message| Diagnostic::new(file, field.value_span.clone(), message);
        if !seen.insert(&field.name) {
            return Err(error("duplicate style property"));
        }
        match (field.name.as_str(), &field.value) {
            ("target", Expr::Text(name)) if !name.is_empty() => {
                selector.component = Some(name.as_str().into())
            }
            ("class", Expr::Text(class)) if class.split_ascii_whitespace().count() == 1 => {
                selector.class = Some(class.as_str().into())
            }
            ("when", Expr::Text(state)) => match state.as_str() {
                "hover" => selector.state.hovered = true,
                "active" => selector.state.active = true,
                "focus" => selector.state.focused = true,
                "disabled" => selector.state.disabled = true,
                _ => return Err(error("unsupported interaction state")),
            },
            _ => fields.push(field.clone()),
        }
    }
    if !node.children.is_empty() || (selector.component.is_none() && selector.class.is_none()) {
        return Err(Diagnostic::new(
            file,
            node.span.clone(),
            "style requires target or class and no child controls",
        ));
    }
    Ok((selector, declarations(file, &fields)?))
}

pub(super) fn scope(
    resolver: &Resolver<'_>,
    fields: &Fields,
    nodes: &[Node],
) -> Result<Option<Sheet>, Diagnostic> {
    if nodes.is_empty() {
        return Ok(None);
    }
    let mut rules = Vec::new();
    let mut states = Vec::new();
    let mut transitions = Vec::new();
    for node in nodes {
        if node.name == "style" {
            rules.push(rule(resolver.file, node)?);
            continue;
        }
        let error = |message: &str| resolver.error(&node.span, message);
        let property = |name: &str| {
            node.properties
                .iter()
                .find(|field| field.name == name)
                .ok_or_else(|| resolver.error(&node.span, format!("{} requires {name}", node.name)))
        };
        let text =
            |name: &str| {
                let field = property(name)?;
                match &field.value {
                    Expr::Text(value) => Ok(Arc::<str>::from(value.as_str())),
                    _ => Err(resolver
                        .error(&field.value_span, format!("{name} requires a literal name"))),
                }
            };
        if node.name == "state" {
            if node.properties.len() != 2 {
                return Err(error("state requires name and when"));
            }
            let predicate = property("when")?;
            let Expr::Bool(active) =
                resolver.eval(&predicate.value, fields, &predicate.value_span)?
            else {
                return Err(
                    resolver.error(&predicate.value_span, "state predicate must be boolean")
                );
            };
            states.push(NamedState {
                name: text("name")?,
                active,
                rules: node
                    .children
                    .iter()
                    .map(|child| rule(resolver.file, child))
                    .collect::<Result<_, _>>()?,
            });
        } else {
            let animations: Vec<_> = node
                .properties
                .iter()
                .filter(|field| field.name.starts_with("animate."))
                .cloned()
                .collect();
            if !node.children.is_empty() || animations.len() + 2 != node.properties.len() {
                return Err(error("transition accepts only from, to and animations"));
            }
            let timing = declarations(resolver.file, &animations)?;
            transitions.push(StateTransition {
                from: text("from")?,
                to: text("to")?,
                background: timing.animate_background,
                offset: timing.animate_offset,
                opacity: timing.animate_opacity,
            });
        }
    }
    let mut sheet = Sheet::new(rules);
    if !states.is_empty() || !transitions.is_empty() {
        sheet = sheet
            .with_states(states, transitions)
            .map_err(|message| resolver.error(&nodes.last().unwrap().span, message))?;
    }
    Ok(Some(sheet))
}
