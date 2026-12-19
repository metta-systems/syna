use super::*;
use std::collections::BTreeSet;
use syna::edit::Lines;
use syntax::{Diagnostic, Document, Expr, Node, Property, Span};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Named(String),
    Slot(usize),
}
pub(super) enum Kind {
    Flex(Flex),
    Grid(Grid),
    Label(Expr),
    Button(Expr, Expr),
    Field {
        name: Expr,
        lines: Lines,
        size: Size,
    },
    Custom(Properties),
}
pub(super) struct Plan {
    pub key: Key,
    pub name: String,
    pub kind: Kind,
    pub click: Option<String>,
    pub placement: Option<GridPlacement>,
    pub opacity: Option<Expr>,
    pub animation: Option<u64>,
    pub children: Vec<Plan>,
}
struct Check<'a, C> {
    registry: &'a Registry<C>,
    file: &'a str,
    ui: &'a Ui,
}
type Result<T> = core::result::Result<T, Diagnostic>;
impl<C> Registry<C> {
    pub(super) fn compile(&self, ui: &Ui, document: &Document) -> Result<Plan> {
        Check {
            registry: self,
            file: &document.file,
            ui,
        }
        .node(&document.root, 0, false, None)
    }
}
impl<C> Check<'_, C> {
    fn error(&self, span: &Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            file: self.file.into(),
            span: span.clone(),
            message: message.into(),
        }
    }
    fn typed(&self, property: &Property, expected: Type) -> Result<Value> {
        let (kind, value) = match &property.value {
            Expr::Text(text) => (Type::Text, Value::Text(text.clone())),
            Expr::Bool(value) => (Type::Bool, Value::Bool(*value)),
            Expr::Number(value) if value.is_finite() => (Type::Number, Value::Number(*value)),
            Expr::Reference(name) => {
                let input = *self.registry.inputs.get(name).ok_or_else(|| {
                    self.error(&property.value_span, format!("unknown input {name}"))
                })?;
                let world = &self.ui.world;
                let kind = match input {
                    Input::Bool(signal) if world.signal_value(signal).is_some() => Type::Bool,
                    Input::Text(signal) if world.signal_value(signal).is_some() => Type::Text,
                    Input::Number(signal) if world.signal_value(signal).is_some() => Type::Number,
                    _ => {
                        return Err(
                            self.error(&property.value_span, format!("missing signal {name}"))
                        );
                    }
                };
                (kind, Value::Binding(input))
            }
            _ => return Err(self.error(&property.value_span, format!("expected {expected:?}"))),
        };
        if kind != expected {
            return Err(self.error(
                &property.value_span,
                format!("expected {expected:?}, found {kind:?}"),
            ));
        }
        Ok(value)
    }

    fn node(
        &self,
        node: &Node,
        index: usize,
        repeated: bool,
        grid: Option<(usize, usize)>,
    ) -> Result<Plan> {
        let name = node.name.as_str();
        let custom = self.registry.components.get(name);
        let allowed: &[&str] = match name {
            "column" | "row" => &["gap"],
            "grid" => &["gap", "rows", "columns"],
            "label" => &["text"],
            "button" => &["text", "enabled", "on click"],
            "text-field" => &["name", "multiline", "width", "height"],
            _ if custom.is_some() => &[],
            _ => return Err(self.error(&node.span, format!("unknown component {name}"))),
        };
        let mut properties = BTreeMap::new();
        for property in &node.properties {
            let key = property.name.as_str();
            let known = matches!(key, "key" | "opacity" | "animate.opacity")
                || grid.is_some() && matches!(key, "grid.row" | "grid.column")
                || allowed.contains(&key)
                || custom.is_some_and(|registration| registration.properties.contains_key(key));
            if !known {
                return Err(self.error(&property.span, format!("unknown property {key} on {name}")));
            }
            if properties
                .insert(property.name.as_str(), property)
                .is_some()
            {
                return Err(self.error(
                    &property.span,
                    format!("duplicate property {}", property.name),
                ));
            }
        }
        let invalid = |property: &Property, expected: &str| {
            self.error(
                &property.value_span,
                format!("{} requires {expected}", property.name),
            )
        };
        let number = |property: &Property, low: f32, high: f32| match property.value {
            Expr::Number(value) if (low..=high).contains(&value) => Ok(value),
            _ => Err(invalid(property, &format!("a number in {low}..={high}"))),
        };
        let integer = |property: &Property, low: usize, high: usize| {
            let value = number(property, low as f32, high as f32)?;
            if value.fract() != 0. {
                return Err(invalid(property, "an integer"));
            }
            Ok(value as usize)
        };
        let key = match properties.remove("key") {
            Some(property) => match &property.value {
                Expr::Text(value) if !value.is_empty() => Key::Named(value.clone()),
                _ => return Err(invalid(property, "a nonempty literal string")),
            },
            None if repeated || name == "text-field" || custom.is_some() => {
                return Err(self.error(&node.span, format!("{name} needs an explicit sibling key")));
            }
            None => Key::Slot(index),
        };
        let placement = if let Some((rows, columns)) = grid {
            let row = properties
                .remove("grid.row")
                .map(|property| integer(property, 0, rows - 1))
                .transpose()?
                .unwrap_or(0);
            let column = properties
                .remove("grid.column")
                .map(|property| integer(property, 0, columns - 1))
                .transpose()?
                .unwrap_or(0);
            Some(GridPlacement::cell(row, column))
        } else {
            None
        };
        let opacity = properties
            .remove("opacity")
            .map(|property| {
                if matches!(property.value, Expr::Reference(_)) {
                    if let Value::Binding(Input::Number(signal)) =
                        self.typed(property, Type::Number)?
                        && !self
                            .ui
                            .world
                            .signal_value(signal)
                            .is_some_and(|value| (0.0..=1.0).contains(value))
                    {
                        return Err(invalid(property, "opacity in 0..=1"));
                    }
                } else {
                    number(property, 0., 1.)?;
                }
                Ok(property.value.clone())
            })
            .transpose()?;
        let animation = properties
            .remove("animate.opacity")
            .map(|property| integer(property, 1, 60000).map(|value| value as u64))
            .transpose()?;
        let text = |property: &Property, allow_binding: bool| {
            if matches!(property.value, Expr::Translate(..) | Expr::Text(_)) {
                return Ok(property.value.clone());
            }
            if allow_binding {
                self.typed(property, Type::Text)?;
                Ok(property.value.clone())
            } else {
                Err(invalid(property, "a string or tr()"))
            }
        };
        let mut child_grid = None;
        let mut click = None;
        let missing = |key: &str| self.error(&node.span, format!("{name} requires {key}"));
        let kind = match name {
            "column" | "row" | "grid" => {
                let gap = properties
                    .remove("gap")
                    .map(|property| number(property, 0., 100000.))
                    .transpose()?
                    .unwrap_or(0.);
                if name == "grid" {
                    let rows = integer(
                        properties.remove("rows").ok_or_else(|| missing("rows"))?,
                        1,
                        1024,
                    )?;
                    let columns = integer(
                        properties
                            .remove("columns")
                            .ok_or_else(|| missing("columns"))?,
                        1,
                        1024,
                    )?;
                    child_grid = Some((rows, columns));
                    let mut layout = Grid::new(
                        vec![Track::Fraction(1.); columns],
                        vec![Track::Fraction(1.); rows],
                    );
                    layout.gap = gap;
                    Kind::Grid(layout)
                } else {
                    Kind::Flex(Flex {
                        axis: if name == "row" {
                            Axis::Row
                        } else {
                            Axis::Column
                        },
                        gap,
                        ..Default::default()
                    })
                }
            }
            "label" | "button" => {
                let caption = text(
                    properties.remove("text").ok_or_else(|| missing("text"))?,
                    true,
                )?;
                if name == "label" {
                    Kind::Label(caption)
                } else {
                    let enabled = if let Some(property) = properties.remove("enabled") {
                        self.typed(property, Type::Bool)?;
                        property.value.clone()
                    } else {
                        Expr::Bool(true)
                    };
                    if let Some(property) = properties.remove("on click") {
                        let Expr::Handler(command) = &property.value else {
                            return Err(invalid(property, "a command"));
                        };
                        if !self.registry.commands.contains_key(command) {
                            return Err(self.error(
                                &property.value_span,
                                format!("unknown command {command}"),
                            ));
                        }
                        click = Some(command.clone());
                    }
                    Kind::Button(caption, enabled)
                }
            }
            "text-field" => {
                let name = text(
                    properties.remove("name").ok_or_else(|| missing("name"))?,
                    false,
                )?;
                let lines = match properties.remove("multiline") {
                    Some(property) => match property.value {
                        Expr::Bool(true) => Lines::Multiple,
                        Expr::Bool(false) => Lines::Single,
                        _ => return Err(invalid(property, "a boolean literal")),
                    },
                    None => Lines::Single,
                };
                let width = properties
                    .remove("width")
                    .map(|property| number(property, 1., 100000.))
                    .transpose()?
                    .unwrap_or(240.);
                let height = properties
                    .remove("height")
                    .map(|property| number(property, 1., 100000.))
                    .transpose()?
                    .unwrap_or(if lines == Lines::Single { 32. } else { 96. });
                if self.ui.layout.text_stats().is_none() {
                    return Err(
                        self.error(&node.span, "install a text engine before mounting fields")
                    );
                }
                Kind::Field {
                    name,
                    lines,
                    size: Size { width, height },
                }
            }
            _ => {
                let registration = custom
                    .ok_or_else(|| self.error(&node.span, format!("unknown component {name}")))?;
                let mut values = Properties::new();
                for (key, expected) in &registration.properties {
                    let property = properties
                        .remove(key.as_str())
                        .ok_or_else(|| missing(key))?;
                    values.insert(key.clone(), self.typed(property, *expected)?);
                }
                Kind::Custom(values)
            }
        };
        debug_assert!(properties.is_empty());
        if !matches!(kind, Kind::Flex(_) | Kind::Grid(_)) && !node.children.is_empty() {
            return Err(self.error(
                &node.children[0].span,
                format!("{name} cannot contain children"),
            ));
        }
        let mut counts = BTreeMap::new();
        for child in &node.children {
            *counts.entry(&child.name).or_insert(0) += 1;
        }
        let mut keys = BTreeSet::new();
        let mut children = Vec::new();
        for (index, child) in node.children.iter().enumerate() {
            let plan = self.node(child, index, counts[&child.name] > 1, child_grid)?;
            if !keys.insert(plan.key.clone()) {
                let key = child
                    .properties
                    .iter()
                    .find(|property| property.name == "key")
                    .unwrap();
                return Err(self.error(&key.value_span, "duplicate sibling key"));
            }
            children.push(plan);
        }
        Ok(Plan {
            key,
            name: node.name.clone(),
            kind,
            click,
            placement,
            opacity,
            animation,
            children,
        })
    }
}
