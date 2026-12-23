//! Embed the drawing in a caller-owned row. Keep paint order across labels.
use {
    super::*,
    kurbo::Affine,
    std::sync::Arc,
    syna_core::{Attached, Entity, Label, LayoutStyle, PaintStyle, TextStyle},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_widgets::{Container, Ui},
};

/// A retained diagram for a dedicated container. The caller supplies its height
/// and accessibility text. Reuse across width changes and virtual row remounts.
pub struct Embedded {
    drawing: Drawing,
    mounted: Option<(Entity, f32, f32, u64, Arc<Sheet>)>,
}

impl Embedded {
    pub fn new(drawing: Drawing) -> Self {
        Self {
            drawing,
            mounted: None,
        }
    }

    pub fn drawing(&self) -> &Drawing {
        &self.drawing
    }

    fn scale(&self, width: f32, zoom: f32) -> f32 {
        (width / self.drawing.width.max(1) as f32).min(zoom)
    }

    pub fn height(&self, width: f32, zoom: f32) -> f32 {
        (self.drawing.height as f32 * self.scale(width, zoom)).ceil()
    }

    /// Retain the same stylesheet across frames to reuse mounted content.
    pub fn update(
        &mut self,
        ui: &mut Ui,
        row: Container,
        width: f32,
        zoom: f32,
        sheet: &Arc<Sheet>,
    ) {
        let scale = self.scale(width, zoom);
        let revision = ui.layout.font_revision();
        if let Some((entity, previous_width, previous_scale, previous_revision, previous_style)) =
            &self.mounted
            && *entity == row.0
            && *previous_width == width
            && *previous_scale == scale
            && *previous_revision == revision
            && Arc::ptr_eq(previous_style, sheet)
        {
            return;
        }
        self.mounted = None;
        let mut children = ui.world.children(row.0).collect::<Vec<_>>().into_iter();
        ui.world
            .set(row.0, LayoutStyle::CONTAINER, Absolute::default().into())
            .unwrap();
        if !scale.is_finite() || scale <= 0. {
            for child in children {
                ui.world.despawn(child);
            }
            return;
        }
        let left = (width - self.drawing.width as f32 * scale) / 2.;
        let root = format!("pele pele-{}", self.drawing.family);
        let mut layers = Vec::new();
        // Preserve the child sequence during resizes and palette changes.
        // If a CSS rule hides a label or group, rebuild only the changed suffix.
        let reuse = |ui: &mut Ui, children: &mut std::vec::IntoIter<Entity>, text: Option<&str>| {
            let child = children.next()?;
            if ui
                .world
                .resolve(child, Label::TEXT)
                .as_ref()
                .map(|label| label.value.as_str())
                == text
            {
                return Some(child);
            }
            ui.world.despawn(child);
            for remaining in children {
                ui.world.despawn(remaining);
            }
            None
        };
        let flush =
            |ui: &mut Ui, layers: &mut Vec<Layer>, children: &mut std::vec::IntoIter<Entity>| {
                if layers.is_empty() {
                    return;
                }
                let group = reuse(ui, children, None)
                    .unwrap_or_else(|| row.child(ui, Absolute::default()).0);
                ui.world
                    .set(
                        group,
                        Attached::<AbsolutePlacement>::VALUE,
                        AbsolutePlacement {
                            left: Some(0.),
                            right: Some(0.),
                            top: Some(0.),
                            bottom: Some(0.),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                ui.world
                    .set(group, PaintStyle::LAYERS, core::mem::take(layers).into())
                    .unwrap();
            };
        for element in &self.drawing.elements {
            let style = resolve(sheet, &root, element);
            let x = left + element.x as f32 * scale;
            let y = element.y as f32 * scale;
            if let Geometry::Text { value, size, bold } = &element.geometry {
                let Some(color) = style.fill else { continue };
                let size = style.font_size.unwrap_or(*size as f32) * scale;
                let spans = if *bold {
                    vec![StyledRange {
                        range: 0..value.len(),
                        style: FaceStyle::Strong,
                    }]
                } else {
                    Vec::new()
                };
                let Some(shaped) = ui.layout.shape_styled(value, size, 1_000_000., &spans) else {
                    continue;
                };
                let Some(line) = shaped.paragraph.lines.first() else {
                    continue;
                };
                flush(ui, &mut layers, &mut children);
                let label =
                    reuse(ui, &mut children, Some(value)).unwrap_or_else(|| row.label(ui, value).0);
                ui.world.set(label, TextStyle::SIZE, size).unwrap();
                ui.world.set(label, TextStyle::COLOR, color).unwrap();
                ui.world.set(label, TextStyle::SPANS, spans).unwrap();
                ui.world
                    .set(
                        label,
                        Attached::<AbsolutePlacement>::VALUE,
                        AbsolutePlacement {
                            left: Some(x - line.advance / 2.),
                            top: Some(y - line.baseline),
                            width: Some(line.advance.ceil() + 1.),
                            ..Default::default()
                        },
                    )
                    .unwrap();
            } else {
                let transform =
                    Affine::translate((x as f64, y as f64)) * Affine::scale(scale as f64);
                let path = transform * shape(&element.geometry, style.radius).path();
                let shape = Shape::Path(path.elements().into());
                if let Some(color) = style.fill
                    && shape.valid(true)
                {
                    layers.push(Layer::Fill {
                        shape: shape.clone(),
                        brush: Brush::Solid(color),
                    });
                }
                if let Some(color) = style.stroke
                    && shape.valid(false)
                    && element.stroke_width > 0.
                {
                    layers.push(Layer::Stroke {
                        shape,
                        brush: Brush::Solid(color),
                        width: element.stroke_width * scale as f64,
                    });
                }
            }
        }
        flush(ui, &mut layers, &mut children);
        for remaining in children {
            ui.world.despawn(remaining);
        }
        self.mounted = Some((row.0, width, scale, revision, sheet.clone()));
    }
}
