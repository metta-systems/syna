use {
    super::{HeadlessApp, Runner},
    serde_json::{Value, json},
    syna_core::Rect,
    syna_inspect::{Formats, identity},
};

pub struct Capture {
    pub image: vello_cpu::Pixmap,
    pub world: Value,
    pub accessibility: Value,
}

fn bounds(area: Rect) -> [f32; 4] {
    [area.x, area.y, area.size.width, area.size.height]
}

impl<A: HeadlessApp> Runner<A> {
    pub fn viewport(&self) -> syna_core::Size {
        self.size
    }

    /// Sample only pixels without inspecting the world or expanding text providers.
    pub fn image(&self) -> Result<vello_cpu::Pixmap, String> {
        let [width, height] = self.pixels;
        if width == 0 {
            return Err("no viewport".into());
        }
        let sampled = self.scene.sample(self.now);
        let scene = sampled.as_ref().map_or(&self.scene, |(scene, _)| scene);
        Ok(syna_render::cpu_frame_scaled(
            scene, width, height, self.scale,
        ))
    }

    /// Observe the committed state without advancing time or consuming a journal.
    pub fn capture(&self) -> Result<Capture, String> {
        let ui = self.app.ui();
        let formats = Formats::default();
        let mut entities = Vec::new();
        for visit in ui.world.traversal().preorder() {
            let item = formats
                .inspect(&ui.world, &ui.layout, visit.entity)
                .ok_or("stale world entry")?;
            let fields = item
                .fields
                .iter()
                .map(|field| {
                    json!({
                        "component": field.component,
                        "name": field.property.name,
                        "value": field.value,
                        "local": field.local,
                        "bound": field.bound,
                        "source": field.source.map(|source| format!("{source:?}"))
                    })
                })
                .collect::<Vec<_>>();

            entities.push(json!({
                "id": identity(item.entity),
                "parent": ui.world.parent(item.entity).map(identity),
                "components": item.components,
                "properties": fields,
                "bounds": item.geometry.map(|(area, _)| bounds(area)),
                "clip": item.geometry.map(|(_, clip)| bounds(clip))
            }));
        }

        let world = json!({
            "keyboard_focus": ui.input().focus().map(identity),
            "entities": entities,
            "epoch": self.scene.epoch,
            "scale": self.scale,
            "viewport": [self.size.width, self.size.height],
            "time_ns": self.now.as_nanos().to_string(),
            "deadline_ns": self.deadline.map(|value| value.as_nanos().to_string())
        });

        let nodes = self
            .window
            .expanded_nodes()
            .map(|(id, node)| {
                let actions = node
                    .actions
                    .iter()
                    .map(|action| format!("{action:?}"))
                    .collect::<Vec<_>>();
                json!({
                    "id": id.0,
                    "role": format!("{:?}", node.role),
                    "label": node.label,
                    "tooltip": node.tooltip,
                    "value": node.value,
                    "bounds": node.bounds.map(bounds),
                    "actions": actions,
                    "url": node.url,
                    "children": node.children.iter().map(|child| child.0).collect::<Vec<_>>(),
                    "disabled": node.disabled,
                    "pressed": node.pressed,
                    "read_only": node.read_only,
                    "checked": node.checked,
                    "selected": node.selected,
                    "level": node.level,
                    "position": node.position,
                    "total": node.total,
                    "item_name": node.item_name,
                    "position_description": node.position_description,
                    "scroll": node.scroll,
                    "row": node.row_index,
                    "column": node.column_index,
                    "column_span": node.column_span,
                    "rows": node.row_count,
                    "columns": node.column_count,
                    "selection": node.selection.map(|selection| {
                        [selection.anchor, selection.focus].map(|point| {
                            json!({
                                "node": point.node.0,
                                "character": point.character_index
                            })
                        })
                    })
                })
            })
            .collect::<Vec<_>>();

        let accessibility = json!({
            "root": syna_a11y::ROOT.0,
            "focus": self.window.focus().0,
            "nodes": nodes
        });

        let image = self.image()?;
        Ok(Capture {
            world,
            accessibility,
            image,
        })
    }
}

impl Capture {
    pub fn compare(&self, actual: &Self) -> Result<(), String> {
        for (name, expected, other) in [
            ("accessibility", &self.accessibility, &actual.accessibility),
            ("world", &self.world, &actual.world),
        ] {
            if expected != other {
                return Err(difference(name, expected, other));
            }
        }
        let expected = self.image.data_as_u8_slice();
        let observed = actual.image.data_as_u8_slice();
        if self.image.width() != actual.image.width()
            || self.image.height() != actual.image.height()
        {
            return Err("image dimensions differ".into());
        }
        if let Some(index) = expected
            .iter()
            .zip(observed)
            .position(|(left, right)| left != right)
        {
            let width = usize::from(self.image.width());
            return Err(format!(
                "pixel ({}, {}) channel {} expected {}, found {}",
                index / 4 % width,
                index / 4 / width,
                index % 4,
                expected[index],
                observed[index]
            ));
        }
        Ok(())
    }
}

fn difference(path: &str, expected: &Value, actual: &Value) -> String {
    match (expected, actual) {
        (Value::Array(left), Value::Array(right)) => {
            for (index, (first, second)) in left.iter().zip(right).enumerate() {
                if first != second {
                    return difference(&format!("{path}[{index}]"), first, second);
                }
            }
            format!(
                "{path} expected {} entries, found {}",
                left.len(),
                right.len()
            )
        }
        (Value::Object(left), Value::Object(right)) => {
            for key in left.keys().chain(right.keys()) {
                if left.get(key) != right.get(key) {
                    return difference(&format!("{path}.{key}"), &expected[key], &actual[key]);
                }
            }
            unreachable!()
        }
        _ => format!("{path} expected {expected}, found {actual}"),
    }
}
