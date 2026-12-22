use super::*;

pub const BASIC: &str = "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";
pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_NODES: usize = 2048;
pub const MAX_DEPTH: usize = 48;

pub fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("expected string {key}"))
}

pub fn path(scope: &str, name: &str) -> Result<String> {
    if name.len() > 2048
        || name.matches('/').count() > MAX_DEPTH
        || name
            .split('~')
            .skip(1)
            .any(|part| !part.starts_with(['0', '1']))
    {
        return Err("invalid JSON pointer".into());
    }
    Ok(if name.starts_with('/') {
        name.into()
    } else if name.is_empty() || name == "." {
        scope.into()
    } else {
        format!("{scope}/{name}")
    })
}

pub fn write(model: &mut Value, pointer: &str, value: Value) -> Result<()> {
    if pointer == "/" || pointer.is_empty() {
        if !value.is_object() && !value.is_null() {
            return Err("expected root object".into());
        }
        *model = if value.is_null() { json!({}) } else { value };
        return Ok(());
    }
    if !pointer.starts_with('/') {
        return Err("expected absolute path".into());
    }
    path("", pointer)?;
    let mut target = model;
    let mut segments = pointer[1..].split('/').peekable();
    while let Some(segment) = segments.next() {
        let key = segment.replace("~1", "/").replace("~0", "~");
        let last = segments.peek().is_none();
        target = match target {
            Value::Object(map) => {
                if last && value.is_null() {
                    map.remove(&key);
                    return Ok(());
                }
                if value.is_null() && !map.contains_key(&key) {
                    return Ok(());
                }
                map.entry(key).or_insert_with(|| json!({}))
            }
            Value::Array(items) => {
                let index = key.parse::<usize>().map_err(|_| "invalid index")?;
                if index >= items.len() {
                    return Err("index outside array".into());
                }
                if last && value.is_null() {
                    items.remove(index);
                    return Ok(());
                }
                &mut items[index]
            }
            _ => return Err("invalid path through scalar".into()),
        };
    }
    *target = value;
    Ok(())
}

#[derive(Clone, Default)]
pub struct Model {
    pub custom: BTreeMap<String, syna_declarative::Descriptor>,
    pub budget: core::cell::Cell<usize>,
    pub data: Value,
    pub nodes: BTreeMap<String, Value>,
    pub filters: BTreeMap<String, Value>,
    pub tabs: BTreeMap<String, usize>,
}

impl Model {
    pub fn reset_budget(&self) {
        self.budget.set(4 * MAX_BYTES)
    }

    pub fn charge(&self, bytes: usize) -> Result<()> {
        self.budget.set(
            self.budget
                .get()
                .checked_sub(bytes)
                .ok_or("expanded content budget exceeded")?,
        );
        Ok(())
    }

    pub fn insert(&mut self, components: &Value, catalog: &Catalog) -> Result<()> {
        let mut seen = BTreeSet::new();
        for node in components.as_array().ok_or("expected components array")? {
            let id = string(node, "id")?;
            if id.is_empty() || id.len() > 128 || !seen.insert(id) {
                return Err(format!("invalid or duplicate ID {id}"));
            }
            let kind = string(node, "component")?;
            self.custom.remove(id);
            if let Some(namespace) = node.get("@catalogId").filter(|value| *value != BASIC) {
                let key = (
                    namespace.as_str().ok_or("invalid catalog")?.into(),
                    kind.into(),
                );
                let descriptor = catalog
                    .components
                    .get(&key)
                    .ok_or("unknown catalog component")?;
                if node.as_object().unwrap().keys().any(|key| {
                    !matches!(key.as_str(), "component" | "id" | "@catalogId")
                        && !descriptor.inputs.contains_key(key.as_str())
                }) {
                    return Err("unknown component input".into());
                }
                self.custom.insert(id.into(), descriptor.clone());
                self.nodes.insert(id.into(), node.clone());
                continue;
            }
            let required: &[&str] = match kind {
                "Row" | "Column" | "List" => &["children"],
                "Button" => {
                    catalog.validate_action(&node["action"])?;
                    &["child", "action"]
                }
                "Card" => &["child"],
                "Text" => &["text"],
                "Icon" => &["name"],
                "Image" => &["url"],
                "Divider" => &[],
                "Tabs" => &["tabs"],
                "TextField" | "CheckBox" => &["label", "value"],
                "DateTimeInput" => &["value"],
                "Slider" => &["value", "max"],
                "ChoicePicker" => &["options", "value"],
                _ => return Err(format!("unsupported component {kind}")),
            };
            for key in required {
                if node[*key].is_null() {
                    return Err(format!("missing {kind}.{key}"));
                }
            }
            let optional: &[&str] = match kind {
                "Row" | "Column" => &["justify", "align"],
                "List" => &["direction", "align"],
                "Text" => &["variant"],
                "Image" => &["fit", "variant"],
                "Divider" => &["axis"],
                "Button" => &["variant", "@checks"],
                "TextField" => &["variant", "placeholder", "@checks"],
                "DateTimeInput" => &["min", "max", "enableDate", "enableTime", "label", "@checks"],
                "ChoicePicker" => &["variant", "filterable", "displayStyle", "label", "@checks"],
                "Slider" => &["min", "steps", "label", "@checks"],
                "CheckBox" => &["@checks"],
                _ => &[],
            };
            for key in node.as_object().unwrap().keys().map(String::as_str) {
                if !matches!(
                    key,
                    "component" | "id" | "weight" | "@accessibility" | "@catalogId" | "@metadata"
                ) && !required.contains(&key)
                    && !optional.contains(&key)
                {
                    return Err(format!("unknown property {kind}.{key}"));
                }
            }
            for key in ["enableTime", "enableDate", "filterable"] {
                if node.get(key).is_some_and(|value| !value.is_boolean()) {
                    return Err(format!("expected boolean {key}"));
                }
            }
            if kind == "Slider" && node.get("min").is_some_and(|min| !min.is_number()) {
                return Err("invalid slider minimum".into());
            }
            if kind == "TextField" && node["variant"] == "obscured" {
                return Err("secure text input unavailable".into());
            }
            if let Some(checks) = node.get("@checks") {
                for check in checks.as_array().ok_or("invalid checks")? {
                    if check.get("condition").is_none() {
                        return Err("missing check condition".into());
                    }
                }
            }
            self.nodes.insert(id.into(), node.clone());
        }
        if self.nodes.len() > MAX_NODES {
            return Err("too many definitions".into());
        }
        self.validate_graph()
    }

    fn validate_graph(&self) -> Result<()> {
        fn visit<'a>(
            model: &'a Model,
            id: &'a str,
            stack: &mut BTreeSet<&'a str>,
            depths: &mut BTreeMap<&'a str, usize>,
        ) -> Result<usize> {
            if let Some(depth) = depths.get(id) {
                return Ok(*depth);
            }
            let Some(node) = model.nodes.get(id) else {
                return Ok(0);
            };
            if model.custom.contains_key(id) {
                return Ok(1);
            }
            if stack.len() >= MAX_DEPTH || !stack.insert(id) {
                return Err("cycle or depth limit".into());
            }
            let mut height = 1;
            let mut child = |value: &'a Value| -> Result<()> {
                let name = value
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or("invalid child ID")?;
                height = height.max(1 + visit(model, name, stack, depths)?);
                Ok(())
            };
            if let Some(value) = node.get("child") {
                child(value)?
            }
            if let Some(children) = node.get("children") {
                if let Some(items) = children.as_array() {
                    let mut unique = BTreeSet::new();
                    for entry in items {
                        child(entry)?;
                        if !unique.insert(entry.as_str()) {
                            return Err("duplicate child".into());
                        }
                    }
                } else {
                    string(children, "path")?;
                    child(&children["componentId"])?;
                }
            }
            if let Some(tabs) = node.get("tabs") {
                for tab in tabs.as_array().ok_or("invalid tabs")? {
                    child(&tab["child"])?;
                }
            }
            if height > MAX_DEPTH {
                return Err("depth limit".into());
            }
            stack.remove(id);
            depths.insert(id, height);
            Ok(height)
        }
        let mut depths = BTreeMap::new();
        for id in self.nodes.keys() {
            visit(self, id, &mut BTreeSet::new(), &mut depths)?;
        }
        Ok(())
    }
}
