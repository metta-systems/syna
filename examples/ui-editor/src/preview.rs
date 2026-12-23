use {
    std::sync::Arc,
    syna::prelude::*,
    syna_declarative::{
        Registry, Screen, Type, controls,
        syntax::{Document, Expr, Node},
        template::Model,
    },
};

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. ";
pub const MAX_BYTES: usize = 16384;
pub const MAX_ROWS: usize = 500;

pub fn lorem(bytes: usize) -> String {
    LOREM.repeat(bytes.div_ceil(LOREM.len()))[..bytes].to_owned()
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub path: String,
    pub name: String,
    pub list: bool,
    pub enabled: bool,
    pub count: usize,
}

impl Sample {
    pub fn limit(&self) -> usize {
        if self.list { MAX_ROWS } else { MAX_BYTES }
    }
}

#[derive(Default)]
pub struct Preview {
    pub samples: Vec<Sample>,
    pub screen: Option<Screen<()>>,
    pub scroll: syna::widgets::form::ScrollGroup,
}

fn key(node: &Node) -> Option<String> {
    node.properties
        .iter()
        .find_map(|property| match &property.value {
            Expr::Text(name) if property.name == "key" => Some(name.clone()),
            _ => None,
        })
}

#[derive(Default)]
struct Generator {
    registry: Registry<()>,
    model: Model,
    samples: Vec<Sample>,
    fields: Vec<(Vec<String>, String)>,
    nodes: usize,
    bytes: usize,
}

impl Generator {
    fn sample(&mut self, old: &[Sample], path: String, name: String, list: bool) -> Sample {
        let sample = old
            .iter()
            .find(|item| item.path == path && item.list == list)
            .cloned()
            .unwrap_or(Sample {
                path,
                name,
                list,
                enabled: false,
                count: if list { 3 } else { 80 },
            });
        self.samples.push(sample.clone());
        sample
    }

    // Work on the imported document. Never rewrite the editor buffer or run app commands.
    fn prepare(
        &mut self,
        node: &mut Node,
        old: &[Sample],
        paths: &[Vec<String>],
        scope: &str,
        index: Option<usize>,
    ) -> Result<(), String> {
        self.nodes += paths.len().max(1);
        if self.nodes > 4096 {
            return Err("Preview exceeds 4096 elements. Reduce item counts.".into());
        }
        if matches!(node.name.as_str(), "toolbar-button" | "heading-button") {
            node.name = "button".into();
            node.properties.retain(|property| property.name != "size");
        }
        if node.name == "style" {
            return Ok(());
        }
        let name = key(node).unwrap_or_else(|| format!("{} {}", node.name, index.unwrap_or(0) + 1));
        let path = format!("{scope}/{name}");
        if node.name == "for" {
            let [binding, identity] = node.properties.as_mut_slice() else {
                return Err("Invalid list".into());
            };
            let Expr::Reference(collection) = &binding.value else {
                return Err("Expected a list model".into());
            };
            let sample = self.sample(old, path.clone(), collection.clone(), true);
            let port = format!("preview.rows{}", self.samples.len());
            binding.value = Expr::Reference(port.clone());
            identity.value = Expr::Reference("previewRow.id".into());
            self.registry
                .collection(&port, &[("id", Type::Id), ("title", Type::Text)]);
            let first = self.samples.len() * 1000;
            let ids = first..first + sample.count;
            self.model.collections.insert(
                port,
                ids.clone()
                    .enumerate()
                    .map(|(index, id)| {
                        [
                            ("id".into(), Expr::Id(id as u64)),
                            ("title".into(), Expr::Text(format!("Item {}", index + 1))),
                        ]
                        .into()
                    })
                    .collect(),
            );
            if paths.len() * sample.count > 4096 {
                return Err("Reduce nested item counts.".into());
            }
            let mut rows = Vec::new();
            for parent in paths {
                for id in ids.clone() {
                    let mut row = parent.clone();
                    row.push(id.to_string());
                    rows.push(row);
                }
            }
            if let [template] = node.children.as_mut_slice() {
                // Label the template in Test data before the collection assigns row IDs.
                if key(template).is_none() {
                    controls::set(template, "key", Expr::Text(binding.name.clone()));
                }
                row_text(template, &binding.name);
                binding.name = "previewRow".into();
                self.prepare(template, old, &rows, &path, None)?;
                template
                    .properties
                    .retain(|property| property.name != "key");
            }
            return Ok(());
        }
        let logical = matches!(
            node.name.as_str(),
            "if" | "else" | "let" | "style" | "animate"
        );
        let mut children = paths.to_vec();
        // A root or a direct list template already has an identity.
        if !logical && index.is_some() {
            if key(node).is_none() {
                controls::set(node, "key", Expr::Text(name.clone()));
            }
            for parent in &mut children {
                parent.push(name.clone());
            }
        }
        node.properties
            .retain(|property| !property.name.starts_with("on "));
        // Standalone forms have no host publishing external enable flags.
        for property in &mut node.properties {
            if matches!(property.name.as_str(), "enabled" | "condition")
                && let Expr::Reference(port) = &property.value
                && port.contains('.')
                && !port.starts_with("find.")
            {
                property.value = Expr::Bool(true);
            }
        }
        if matches!(
            node.name.as_str(),
            "text-field" | "markdown-view" | "button" | "label"
        ) {
            let sample = self.sample(old, path.clone(), name.clone(), false);
            if sample.enabled {
                self.bytes += sample.count * paths.len().max(1);
                if self.bytes > 1_048_576 {
                    return Err("Reduce generated text to 1 MiB or less.".into());
                }
            }
            if node.name == "markdown-view" {
                if sample.enabled {
                    node.properties.retain(|property| property.name != "source");
                    controls::set(node, "source", Expr::Text(lorem(sample.count)));
                }
            } else if node.name == "text-field" {
                let text = if sample.enabled {
                    lorem(sample.count)
                } else {
                    String::new()
                };
                for target in &children {
                    self.fields.push((target.clone(), text.clone()));
                }
            } else {
                let text = node
                    .properties
                    .iter_mut()
                    .find(|property| property.name == "text");
                if let Some(text) = text {
                    if sample.enabled {
                        text.value = Expr::Text(lorem(sample.count))
                    } else if let Expr::Reference(port) = &text.value
                        && port.contains('.')
                        && !port.starts_with("previewRow.")
                    {
                        text.value = Expr::Text(port.to_owned());
                    }
                } else {
                    controls::set(
                        node,
                        "text",
                        Expr::Text(if sample.enabled {
                            lorem(sample.count)
                        } else {
                            String::new()
                        }),
                    );
                }
            }
        }
        for (index, child) in node.children.iter_mut().enumerate() {
            self.prepare(child, old, &children, &path, Some(index))?;
        }
        Ok(())
    }
}

fn row_text(node: &mut Node, item: &str) {
    for property in &mut node.properties {
        if property.name == "text"
            && let Expr::Reference(port) = &mut property.value
            && port
                .split_once('.')
                .is_some_and(|(prefix, _)| prefix == item)
        {
            *port = "previewRow.title".into();
        }
    }
    for child in &mut node.children {
        row_text(child, item)
    }
}

impl Preview {
    pub fn mount(
        &mut self,
        ui: &mut Ui,
        parent: Container,
        mut document: Document,
        width: Signal<f32>,
    ) -> Result<(), String> {
        let mut generator = Generator::default();
        generator
            .registry
            .component::<syna_markdown_view::MarkdownView>();
        generator
            .registry
            .input("viewport.width", syna_declarative::Input::Number(width));
        let source = include_str!("../../markdown-common/sample.md");
        for (port, field, value) in [
            ("find", "open", Expr::Bool(false)),
            ("find", "missed", Expr::Bool(false)),
            ("editor", "name", Expr::Text("Alex".into())),
            ("editor", "gender", Expr::Text("other".into())),
            ("initial", "source", Expr::Text(source.into())),
        ] {
            let kind = if matches!(value, Expr::Bool(_)) {
                Type::Bool
            } else {
                Type::Text
            };
            generator.registry.outputs(port, &[(field, kind)]);
            generator
                .model
                .values
                .insert(format!("{port}.{field}"), value);
        }
        generator.prepare(&mut document.root, &self.samples, &[vec![]], "", None)?;
        let mut screen = Arc::new(generator.registry)
            .mount_with(ui, parent, &document, &generator.model)
            .map_err(|error| error.to_string())?;
        // Fill short previews and let long lists extend into the scrollable area.
        ui.world
            .set(
                screen.entity(&[]).unwrap(),
                Attached::<FlexItem>::VALUE,
                FlexItem {
                    grow: 1.,
                    shrink: 0.,
                    ..Default::default()
                },
            )
            .unwrap();
        for (path, text) in generator.fields {
            let names = path.iter().map(String::as_str).collect::<Vec<_>>();
            if let Some(field) = screen.field(&names) {
                field.set_text(ui, &text);
            }
        }
        if let Some(previous) = self.screen.replace(screen) {
            previous.unmount(ui);
        }
        self.samples = generator.samples;
        self.scroll = Default::default();
        self.scroll.attach(ui, parent, false);
        Ok(())
    }
}
