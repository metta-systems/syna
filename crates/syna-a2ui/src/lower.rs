use {
    super::*,
    syna_declarative::{
        controls::*,
        syntax::{Expr, Node},
    },
    syna_widgets::form::{Selection, Slider, icon_text as icon},
};

pub type Address = Vec<String>;

#[derive(Debug)]
pub enum Route {
    Action(String, String),
    Set(Target, Value),
    Choice(Target, Selection, String),
    Tab(String, usize),
    Track(Target, Slider),
}

#[derive(Default)]
pub struct Plan {
    pub lists: BTreeMap<Address, bool>,
    pub routes: BTreeMap<Address, Route>,
    pub fields: BTreeMap<Address, (Target, String)>,
    pub captions: BTreeMap<Address, String>,
    pub ids: BTreeMap<String, Address>,
    pub decorations: BTreeMap<Address, Decoration>,
    count: usize,
}

#[derive(PartialEq)]
pub enum Decoration {
    Card,
    Divider(bool),
    Image(String),
    Size(u16),
}

fn child(parent: &Address, key: &str) -> Address {
    let mut address = parent.clone();
    address.push(key.into());
    address
}

#[derive(Debug, Clone)]
pub enum Target {
    Data(String),
    Literal(String),
    Filter(String),
}

impl Target {
    pub fn read<'a>(&self, model: &'a Model) -> &'a Value {
        match self {
            Self::Data(pointer) => model.data.pointer(pointer).unwrap_or(&Value::Null),
            Self::Literal(id) => &model.nodes[id]["value"],
            Self::Filter(key) => model.filters.get(key).unwrap_or(&Value::Null),
        }
    }

    pub fn set(&self, model: &mut Model, value: Value) -> Result<()> {
        match self {
            Self::Data(pointer) => write(&mut model.data, pointer, value)?,
            Self::Literal(id) => model.nodes.get_mut(id).ok_or("missing source")?["value"] = value,
            Self::Filter(key) => {
                model.filters.insert(key.clone(), value);
            }
        }
        Ok(())
    }
}

fn target(scope: &str, node: &Value) -> Result<Target> {
    if node["value"].is_object() {
        let pointer = path(scope, string(&node["value"], "@path")?)?;
        if pointer == "/" || pointer.is_empty() {
            return Err("cannot edit root object".into());
        }
        Ok(Target::Data(pointer))
    } else {
        Ok(Target::Literal(string(node, "id")?.into()))
    }
}

pub fn strings(value: Value) -> Result<Vec<String>> {
    if value.is_null() {
        return Ok(vec![]);
    }
    serde_json::from_value(value).map_err(|_| "expected list of strings".into())
}

impl Plan {
    fn reserve(&mut self, amount: usize) -> Result<()> {
        self.count += amount;
        if self.count > MAX_NODES {
            return Err("expanded surface too large".into());
        }
        Ok(())
    }

    fn caption(&mut self, address: &Address, text: String) -> Expr {
        self.captions.insert(address.clone(), text);
        Expr::Text(String::new())
    }

    pub fn build(
        &mut self,
        model: &Model,
        id: &str,
        address: &Address,
        scope: &str,
    ) -> Result<Option<Node>> {
        let Some(component) = model.nodes.get(id) else {
            return Ok(None);
        };
        self.reserve(1)?;
        model.charge(scope.len() + id.len() + address.iter().map(String::len).sum::<usize>())?;
        self.ids.entry(id.into()).or_insert_with(|| address.clone());
        let kind = string(component, "component")?;
        let key = address.last().map_or(id, String::as_str);
        if let Some(contract) = model.custom.get(id) {
            use syna_contracts::Kind;
            let mut custom = node(contract.name, key);
            for (&name, property) in &contract.inputs {
                if let Some(raw) = component.get(name) {
                    let value = model.resolve(scope, raw)?;
                    let literal = match (property.kind, value) {
                        (Kind::Text | Kind::Message, Value::String(text)) => Expr::Text(text),
                        (Kind::Number, Value::Number(number)) => Expr::Number(
                            number
                                .as_f64()
                                .map(|number| number as f32)
                                .filter(|number| number.is_finite())
                                .ok_or("invalid number")?,
                        ),
                        (Kind::Bool, Value::Bool(flag)) => Expr::Bool(flag),
                        (Kind::Id, Value::Number(number)) => {
                            Expr::Id(number.as_u64().ok_or("invalid ID")?)
                        }
                        _ => return Err(format!("invalid input {name}")),
                    };
                    set(&mut custom, name, literal);
                }
            }
            return Ok(Some(custom));
        }
        let text = |property: &str| model.text(scope, &component[property]);
        let value = || model.resolve(scope, &component["value"]);
        let mut errors = vec![];
        if let Some(checks) = component["@checks"].as_array() {
            for check in checks {
                if !functions::valid(&model.resolve(scope, &check["condition"])?)? {
                    errors.push(model.text(scope, &check["message"])?)
                }
            }
        }
        let mut result = match kind {
            "Text" | "Icon" => {
                let caption = if kind == "Icon" {
                    icon(&text("name")?)
                } else {
                    text("text")?
                };
                if let Some(variant) = component["variant"].as_str() {
                    let size = match variant {
                        "h1" => 32,
                        "h2" => 26,
                        "h3" => 22,
                        "h4" => 20,
                        "h5" => 18,
                        "caption" => 12,
                        _ => 16,
                    };
                    self.decorations
                        .insert(address.clone(), Decoration::Size(size));
                }
                label(key, self.caption(address, caption))
            }
            "Image" => {
                self.decorations
                    .insert(address.clone(), Decoration::Image(text("url")?));
                group(key, false, 0.)
            }
            "Divider" => {
                self.decorations.insert(
                    address.clone(),
                    Decoration::Divider(component["axis"] == "vertical"),
                );
                group(key, false, 0.)
            }
            "Row" | "Column" | "List" | "Card" => {
                let mut layout = group(
                    key,
                    kind == "Row" || component["direction"] == "horizontal",
                    8.,
                );
                for name in ["align", "justify"] {
                    if let Some(value) = component.get(name) {
                        set(&mut layout, name, Expr::Text(model.text(scope, value)?))
                    }
                }
                if kind == "Card" {
                    for side in ["top", "bottom", "left", "right"] {
                        set(&mut layout, side, Expr::Number(12.))
                    }
                    self.decorations.insert(address.clone(), Decoration::Card);
                    let name = string(component, "child")?;
                    if let Some(content) = self.build(model, name, &child(address, name), scope)? {
                        layout.children.push(content)
                    }
                } else if let Some(children) = component["children"].as_array() {
                    for entry in children {
                        let name = entry.as_str().ok_or("expected ID")?;
                        if let Some(content) =
                            self.build(model, name, &child(address, name), scope)?
                        {
                            layout.children.push(content)
                        }
                    }
                } else {
                    let template = &component["children"];
                    let name = string(template, "componentId")?;
                    let base = path(scope, string(template, "path")?)?;
                    if let Some(items) = model.data.pointer(&base).filter(|items| !items.is_null())
                    {
                        let mut keys = BTreeSet::new();
                        for (index, item) in items
                            .as_array()
                            .ok_or("expected collection")?
                            .iter()
                            .enumerate()
                        {
                            let item_key = item["id"]
                                .as_str()
                                .map_or_else(|| format!("#{index}"), |id| format!("id:{id}"));
                            if item_key.len() > 256 || !keys.insert(item_key.clone()) {
                                return Err("duplicate or oversized list key".into());
                            }
                            if let Some(content) = self.build(
                                model,
                                name,
                                &child(address, &item_key),
                                &format!("{base}/{index}"),
                            )? {
                                layout.children.push(content)
                            }
                        }
                    }
                }
                if kind == "List" {
                    self.lists
                        .insert(address.clone(), component["direction"] == "horizontal");
                    for entry in &mut layout.children {
                        set(entry, "flex.shrink", Expr::Number(0.))
                    }
                }
                layout
            }
            "Tabs" => {
                let tabs = component["tabs"].as_array().ok_or("invalid tabs")?;
                self.reserve(tabs.len())?;
                let state = serde_json::to_string(address).unwrap();
                let active = model
                    .tabs
                    .get(&state)
                    .copied()
                    .unwrap_or_default()
                    .min(tabs.len().saturating_sub(1));
                let mut titles = Vec::new();
                for (index, tab) in tabs.iter().enumerate() {
                    titles.push(model.text(scope, &tab["title"])?);
                    self.routes.insert(
                        child(&child(address, "headers"), &index.to_string()),
                        Route::Tab(state.clone(), index),
                    );
                }
                let content = if let Some(tab) = tabs.get(active) {
                    let name = string(tab, "child")?;
                    self.build(model, name, &child(address, &format!("page:{name}")), scope)?
                } else {
                    None
                };
                syna_declarative::controls::tabs(key, titles, active, content, "activate")
            }
            "Button" => {
                let name = string(component, "child")?;
                let Some(content) = model.nodes.get(name) else {
                    return Ok(None);
                };
                let caption = match string(content, "component")? {
                    "Text" => model.text(scope, &content["text"])?,
                    "Icon" => icon(&model.text(scope, &content["name"])?),
                    _ => return Err("button requires text or icon content".into()),
                };
                self.ids
                    .entry(name.into())
                    .or_insert_with(|| address.clone());
                if errors.is_empty() {
                    self.routes
                        .insert(address.clone(), Route::Action(id.into(), scope.into()));
                }
                button(key, Expr::Text(caption), errors.is_empty(), "activate")
            }
            "CheckBox" => {
                let checked = match value()? {
                    Value::Null => false,
                    Value::Bool(value) => value,
                    _ => return Err("expected boolean".into()),
                };
                let title = text("label")?;
                self.routes.insert(
                    address.clone(),
                    Route::Set(target(scope, component)?, json!(!checked)),
                );
                selection_button(key, title, Selection::CheckBox, checked, "activate")
            }
            "ChoicePicker" => {
                let options = component["options"].as_array().ok_or("invalid choices")?;
                self.reserve(options.len())?;
                let chips = component["displayStyle"] == "chips";
                let mode = if component["variant"] == "multipleSelection" {
                    Selection::CheckBox
                } else {
                    Selection::Radio
                };
                let selected = strings(value()?)?;
                let filter = if component["filterable"] == true {
                    let local = Target::Filter(serde_json::to_string(address).unwrap());
                    let query = local.read(model).as_str().unwrap_or_default();
                    self.fields
                        .insert(child(address, "filter"), (local, query.into()));
                    Some(query)
                } else {
                    None
                };
                let mut items = Vec::new();
                for (index, option) in options.iter().enumerate() {
                    let option_value = string(option, "value")?;
                    let name = model.text(scope, &option["label"])?;
                    items.push((name, selected.iter().any(|entry| entry == option_value)));
                    self.routes.insert(
                        child(address, &index.to_string()),
                        Route::Choice(target(scope, component)?, mode, option_value.into()),
                    );
                }
                choices(
                    key,
                    text("label")?,
                    match (chips, mode) {
                        (true, Selection::Radio) => Selection::RadioChip,
                        (true, _) => Selection::Chip,
                        _ => mode,
                    },
                    filter,
                    items,
                    "activate",
                )
            }
            "Slider" => {
                let min = component["min"].as_f64().unwrap_or(0.);
                let max = component["max"].as_f64().ok_or("invalid maximum")?;
                let steps = component
                    .get("steps")
                    .map(|steps| {
                        steps
                            .as_u64()
                            .and_then(|count| u32::try_from(count).ok())
                            .ok_or("invalid steps")
                    })
                    .transpose()?;
                let slider = Slider::new(min, max, steps).ok_or("invalid slider range")?;
                let current = match value()? {
                    Value::Null => min,
                    number => number.as_f64().ok_or("invalid slider value")?,
                };
                let pointer = target(scope, component)?;
                for (part, forward) in [("less", false), ("more", true)] {
                    self.routes.insert(
                        child(address, part),
                        Route::Set(pointer.clone(), json!(slider.step(current, forward))),
                    );
                }
                self.routes
                    .insert(child(address, "track"), Route::Track(pointer, slider));
                syna_declarative::controls::slider(key, text("label")?, slider, current, "activate")
            }
            "DateTimeInput" => {
                let picker = syna_widget_datetime::DateTimeInput {
                    date: component["enableDate"].as_bool().unwrap_or(true),
                    time: component["enableTime"].as_bool().unwrap_or(false),
                };
                let mut layout = group(key, false, 4.);
                let name = text("label")?;
                if !name.is_empty() {
                    layout.children.push(label("label", Expr::Text(name)))
                }
                let (controls, steps) = picker.build(
                    "picker",
                    &text("value")?,
                    &text("min")?,
                    &text("max")?,
                    "activate",
                )?;
                for (name, value) in steps {
                    self.routes.insert(
                        child(&child(address, "picker"), &name),
                        Route::Set(target(scope, component)?, json!(value)),
                    );
                }
                layout.children.push(controls);
                layout
            }
            "TextField" => {
                let name = text("label")?;
                let current = text("value")?;
                let hint = if current.is_empty() {
                    text("placeholder")?
                } else {
                    String::new()
                };
                self.fields.insert(
                    child(address, "input"),
                    (target(scope, component)?, current),
                );
                self.ids.insert(id.into(), child(address, "input"));
                labelled_field(key, &name, &hint, component["variant"] == "longText")
            }
            _ => return Err(format!("unsupported {kind}")),
        };
        if result.name == "column" {
            for (index, error) in errors.into_iter().enumerate() {
                self.reserve(1)?;
                result
                    .children
                    .push(label(&format!("error{index}"), Expr::Text(error)))
            }
        }
        if let Some(weight) = component.get("weight").filter(|_| !address.is_empty()) {
            let weight = weight
                .as_f64()
                .filter(|value| *value > 0. && *value <= 100000.)
                .ok_or("invalid weight")?;
            set(&mut result, "flex.weight", Expr::Number(weight as f32));
        }
        Ok(Some(result))
    }
}
