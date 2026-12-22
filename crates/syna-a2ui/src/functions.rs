use {
    super::*,
    chrono::{DateTime, Utc},
    regex::RegexBuilder,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Text,
    Number,
    Boolean,
}

impl Type {
    fn accepts(self, value: &Value) -> bool {
        match self {
            Self::Text => value.is_string(),
            Self::Number => value.is_number(),
            Self::Boolean => value.is_boolean(),
        }
    }
}

type Signature = BTreeMap<String, Type>;

/// The host decides whether to execute a validated local request or send an event.
#[derive(Debug, PartialEq)]
pub enum Dispatch {
    Producer(Value),
    Local { name: String, args: Value },
}

#[derive(Default)]
pub struct Catalog {
    pub(crate) components: BTreeMap<(String, String), syna_declarative::Descriptor>,
    pub(crate) register: BTreeMap<&'static str, fn(&mut Registry<()>)>,
    events: BTreeMap<String, Signature>,
    functions: BTreeMap<String, Signature>,
    pub(crate) images: BTreeMap<String, syna::core::Bitmap>,
}

impl Catalog {
    /// Expose a trusted native leaf under a component-level catalog ID.
    /// Only scalar inputs from its component contract cross the bridge.
    pub fn component<T: syna_declarative::Component>(
        &mut self,
        catalog: &str,
        name: &str,
    ) -> Result<()> {
        let description = T::describe();
        let key = (catalog.to_owned(), name.to_owned());
        if catalog == BASIC
            || catalog.is_empty()
            || name.is_empty()
            || self.components.contains_key(&key)
            || self.register.contains_key(description.name)
            || matches!(
                description.name,
                "column"
                    | "row"
                    | "grid"
                    | "stack"
                    | "absolute"
                    | "label"
                    | "button"
                    | "text-field"
            )
        {
            return Err("reserved or duplicate registration".into());
        }
        self.register
            .insert(description.name, Registry::component::<T>);
        self.components.insert(key, description);
        Ok(())
    }

    pub fn event(&mut self, name: &str, fields: &[(&str, Type)]) {
        self.events.insert(name.into(), signature(fields));
    }

    /// Register a user-activation-only function. Calls in data bindings are never routed here.
    pub fn function(&mut self, name: &str, fields: &[(&str, Type)]) {
        self.functions.insert(name.into(), signature(fields));
    }

    /// Resolve only exact host-supplied assets. No URI parsing or network access.
    pub fn image(&mut self, key: &str, image: syna::core::Bitmap) {
        self.images.insert(key.into(), image);
    }

    pub(crate) fn validate_action<'a>(
        &self,
        action: &'a Value,
    ) -> Result<(&'a str, &'a Value, bool)> {
        let (name, args, signature, local) = match (action.get("event"), action.get("functionCall"))
        {
            (Some(event), None) => {
                let name = string(event, "name")?;
                (name, &event["context"], self.events.get(name), false)
            }
            (None, Some(call)) => {
                let name = string(call, "@call")?;
                if call.get("catalogId").is_some_and(|id| id != BASIC) {
                    return Err("unknown function catalog".into());
                }
                (name, &call["args"], self.functions.get(name), true)
            }
            _ => return Err("expected exactly one action".into()),
        };
        let signature = signature.ok_or_else(|| format!("unauthorized action {name}"))?;
        if !(args.is_null() && signature.is_empty())
            && !args.as_object().is_some_and(|map| {
                map.len() == signature.len() && signature.keys().all(|key| map.contains_key(key))
            })
        {
            return Err(format!("invalid arguments for {name}"));
        }
        Ok((name, args, local))
    }

    pub(crate) fn dispatch(
        &self,
        model: &Model,
        surface: &str,
        id: &str,
        scope: &str,
    ) -> Result<Dispatch> {
        model.reset_budget();
        let (name, args, local) = self.validate_action(&model.nodes[id]["action"])?;
        let signature = if local {
            &self.functions[name]
        } else {
            &self.events[name]
        };
        let mut context = json!({});
        for (key, kind) in signature {
            let value = model.resolve(scope, &args[key])?;
            if !kind.accepts(&value) {
                return Err(format!("invalid {name}.{key}"));
            }
            context[key] = value;
        }
        if local {
            return Ok(Dispatch::Local {
                name: name.into(),
                args: context,
            });
        }
        let timestamp = DateTime::<Utc>::from(std::time::SystemTime::now()).to_rfc3339();
        Ok(Dispatch::Producer(json!({"version":"1.0","action":{
            "name":name,"context":context,"surfaceId":surface,"sourceComponentId":id,"timestamp":timestamp
        }})))
    }
}

fn signature(fields: &[(&str, Type)]) -> Signature {
    fields
        .iter()
        .map(|(key, kind)| ((*key).into(), *kind))
        .collect()
}

pub fn valid(value: &Value) -> Result<bool> {
    value
        .as_bool()
        .or_else(|| value["valid"].as_bool())
        .ok_or_else(|| "expected validation result".into())
}

impl Model {
    pub fn resolve(&self, scope: &str, value: &Value) -> Result<Value> {
        let resolved = self.expression(scope, value)?;
        let bytes = match &resolved {
            Value::String(text) => text.len(),
            Value::Array(_) | Value::Object(_) => serde_json::to_vec(&resolved)
                .map_err(|error| error.to_string())?
                .len(),
            _ => 8,
        };
        self.charge(bytes + 16)?;
        Ok(resolved)
    }

    fn expression(&self, scope: &str, value: &Value) -> Result<Value> {
        if let Some(reference) = value.get("@path") {
            let pointer = path(scope, reference.as_str().ok_or("invalid data path")?)?;
            return Ok(self
                .data
                .pointer(if pointer == "/" { "" } else { &pointer })
                .cloned()
                .unwrap_or_default());
        }
        if let Some(call) = value.get("@call") {
            if value.get("catalogId").is_some_and(|id| id != BASIC) {
                return Err("unknown function catalog".into());
            }
            if call == "@index" {
                return Ok(json!(
                    scope
                        .rsplit('/')
                        .next()
                        .and_then(|index| index.parse::<usize>().ok())
                ));
            }
            let mut args = json!({});
            for (key, arg) in value["args"]
                .as_object()
                .ok_or("expected function arguments")?
            {
                args[key] = self.resolve(scope, arg)?;
            }
            return self.evaluate(scope, call.as_str().ok_or("invalid function")?, &args);
        }
        if let Some(items) = value.as_array() {
            return items
                .iter()
                .map(|item| self.resolve(scope, item))
                .collect::<Result<Vec<_>>>()
                .map(Value::Array);
        }
        if value.is_object() {
            return Err("expected a binding or function".into());
        }
        Ok(value.clone())
    }

    pub fn text(&self, scope: &str, value: &Value) -> Result<String> {
        match self.resolve(scope, value)? {
            Value::String(text) => Ok(text),
            Value::Null => Ok(String::new()),
            _ => Err("expected string binding".into()),
        }
    }

    fn evaluate(&self, scope: &str, name: &str, args: &Value) -> Result<Value> {
        let value = &args["value"];
        let text = value.as_str().unwrap_or("");
        let number = value
            .as_f64()
            .or_else(|| text.parse::<f64>().ok())
            .filter(|value| value.is_finite());
        let check = |valid: bool| json!({"valid":valid});
        let within = |number: f64| {
            number >= args["min"].as_f64().unwrap_or(f64::NEG_INFINITY)
                && number <= args["max"].as_f64().unwrap_or(f64::INFINITY)
        };
        Ok(match name {
            "required" => check(
                !value.is_null()
                    && value.as_str().is_none_or(|text| !text.trim().is_empty())
                    && value.as_array().is_none_or(|items| !items.is_empty())
                    && value != false,
            ),
            "length" => check(within(
                value
                    .as_array()
                    .map_or_else(|| text.chars().count(), Vec::len) as f64,
            )),
            "numeric" => check(number.is_some_and(within)),
            "email" => check(
                !text.contains(char::is_whitespace)
                    && text.split_once('@').is_some_and(|(user, domain)| {
                        !user.is_empty()
                            && !domain.contains('@')
                            && domain
                                .split_once('.')
                                .is_some_and(|(left, right)| !left.is_empty() && !right.is_empty())
                    }),
            ),
            "regex" => {
                let pattern = string(args, "pattern")?;
                if pattern.chars().count() > 256
                    || pattern.contains("(?")
                    || pattern.contains("\\p")
                    || pattern.contains("\\P")
                {
                    return Err("unsupported pattern".into());
                }
                let regex = RegexBuilder::new(pattern)
                    .size_limit(65536)
                    .dfa_size_limit(65536)
                    .build()
                    .map_err(|error| error.to_string())?;
                check(text.chars().count() <= 4096 && regex.is_match(text))
            }
            "and" | "or" => {
                let values = args["values"]
                    .as_array()
                    .ok_or("expected values")?
                    .iter()
                    .map(valid)
                    .collect::<Result<Vec<_>>>()?;
                check(if name == "and" {
                    values.iter().all(|value| *value)
                } else {
                    values.iter().any(|value| *value)
                })
            }
            "not" => check(!valid(value)?),
            "pluralize" => {
                let form = match number.ok_or("expected number")? {
                    0. => "zero",
                    1. => "one",
                    2. => "two",
                    _ => "other",
                };
                args.get(form).unwrap_or(&args["other"]).clone()
            }
            "formatString" => {
                let mut output = String::new();
                let mut rest = text;
                while let Some((prefix, expression)) = rest.split_once("${") {
                    let (reference, suffix) =
                        expression.split_once('}').ok_or("unclosed interpolation")?;
                    let field = self.resolve(scope, &json!({"@path":reference.trim()}))?;
                    output.push_str(prefix);
                    if !field.is_null() {
                        if !field.is_string() && !field.is_number() && !field.is_boolean() {
                            return Err("expected scalar".into());
                        }
                        output.push_str(
                            &field
                                .as_str()
                                .map_or_else(|| field.to_string(), str::to_owned),
                        );
                    }
                    if output.len() > MAX_BYTES {
                        return Err("formatted text exceeds budget".into());
                    }
                    rest = suffix;
                }
                output.push_str(rest);
                json!(output)
            }
            "formatCurrency" | "formatNumber" => {
                let number = number.ok_or("expected number")?;
                let currency = name == "formatCurrency";
                let decimals = args["decimals"]
                    .as_u64()
                    .unwrap_or(if currency { 2 } else { 3 });
                if decimals > 20 {
                    return Err("too many decimals".into());
                }
                let mut formatted = format!("{:.*}", decimals as usize, number.abs());
                if !currency && args.get("decimals").is_none() {
                    formatted = formatted.trim_end_matches('0').trim_end_matches('.').into()
                }
                if args["grouping"] != false {
                    let mut position = formatted.find('.').unwrap_or(formatted.len());
                    while position > 3 {
                        position -= 3;
                        formatted.insert(position, ',');
                    }
                }
                if currency {
                    let prefix = match string(args, "currency")? {
                        "USD" => "$".into(),
                        "EUR" => "€".into(),
                        "GBP" => "£".into(),
                        code => format!("{code} "),
                    };
                    formatted.insert_str(0, &prefix)
                }
                if number.is_sign_negative() {
                    formatted.insert(0, '-')
                }
                json!(formatted)
            }
            "formatDate" => {
                let date = DateTime::parse_from_rfc3339(text).map_err(|error| error.to_string())?;
                let format = string(args, "format")?;
                if format.contains('%') || format.len() > 128 {
                    return Err("invalid date format".into());
                }
                let pattern = format
                    .replace("yyyy", "%Y")
                    .replace("MMMM", "%B")
                    .replace("MMM", "%b")
                    .replace("MM", "%m")
                    .replace("dd", "%d")
                    .replace("HH", "%H")
                    .replace("mm", "%M")
                    .replace("ss", "%S");
                json!(date.format(&pattern).to_string())
            }
            _ => return Err(format!("unsupported expression {name}")),
        })
    }
}

#[test]
fn basic_functions_resolve_against_current_scope_without_dispatch() {
    let model = Model {
        data: json!({"rows":[{"title":"Note"}]}),
        ..Default::default()
    };
    model.reset_budget();
    for (name, args, expected) in [
        ("required", json!({"value":""}), json!({"valid":false})),
        (
            "length",
            json!({"value":"なまえ","min":3,"max":3}),
            json!({"valid":true}),
        ),
        (
            "regex",
            json!({"value":"123","pattern":"^[0-9]+$"}),
            json!({"valid":true}),
        ),
        (
            "numeric",
            json!({"value":"8","min":9}),
            json!({"valid":false}),
        ),
        (
            "email",
            json!({"value":"name@example.org"}),
            json!({"valid":true}),
        ),
        (
            "and",
            json!({"values":[true,false]}),
            json!({"valid":false}),
        ),
        ("or", json!({"values":[true,false]}), json!({"valid":true})),
        ("not", json!({"value":false}), json!({"valid":true})),
        ("formatNumber", json!({"value":2300}), json!("2,300")),
        (
            "formatCurrency",
            json!({"value":23,"currency":"EUR"}),
            json!("€23.00"),
        ),
        (
            "formatString",
            json!({"value":"Title ${title}"}),
            json!("Title Note"),
        ),
        (
            "formatDate",
            json!({"value":"2026-12-20T01:00:00Z","format":"yyyy-MM-dd"}),
            json!("2026-12-20"),
        ),
        (
            "pluralize",
            json!({"value":1,"one":"one","other":"many"}),
            json!("one"),
        ),
        ("@index", json!({}), json!(0)),
    ] {
        assert_eq!(
            model
                .resolve("/rows/0", &json!({"@call":name,"args":args}))
                .unwrap(),
            expected,
            "{name}"
        );
    }
    assert!(
        model
            .resolve(
                "",
                &json!({"@call":"openUrl","args":{"url":"https://example.org"}})
            )
            .is_err()
    );
}
