use {
    super::*,
    crate::{drawing::*, metrics::width},
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub name: String,
    pub class: String,
    pub value: f64,
    pub children: Vec<usize>,
    pub series: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Treemap {
    pub tiles: Vec<Tile>,
    pub roots: Vec<usize>,
    pub classes: BTreeMap<String, ChartStyle>,
    pub padding: u32,
    pub value_format: String,
}

pub(super) fn parse(lines: Vec<Statement>, config: Config) -> Result<Diagram, Error> {
    let mut chart = Treemap {
        tiles: Vec::new(),
        roots: Vec::new(),
        classes: BTreeMap::new(),
        padding: config.padding,
        value_format: config.value_format,
    };
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for line in lines {
        if let Some(definition) = line.text.strip_prefix("classDef ") {
            let (class, style) = definition
                .split_once(char::is_whitespace)
                .ok_or_else(|| line.syntax("missing class style"))?;
            chart
                .classes
                .entry(class.into())
                .or_default()
                .update(&line, style)?;
            continue;
        }
        let (name, rest) = line
            .text
            .strip_prefix('"')
            .and_then(|text| text.split_once('"'))
            .ok_or_else(|| line.syntax("expected quoted tile name"))?;
        let (rest, class) = rest.split_once(":::").unwrap_or((rest, ""));
        let value = rest
            .trim()
            .strip_prefix(':')
            .map(|value| line.number(value))
            .transpose()?;
        if value.is_none() && !rest.trim().is_empty() {
            return Err(line.syntax("invalid treemap value"));
        }
        while stack
            .last()
            .is_some_and(|(indent, _)| *indent >= line.indent)
        {
            stack.pop();
        }
        let index = chart.tiles.len();
        let series = if let Some(&(_, parent)) = stack.last() {
            chart.tiles[parent].children.push(index);
            chart.tiles[parent].series
        } else {
            chart.roots.push(index);
            chart.roots.len() - 1
        };
        if value.is_none() {
            stack.push((line.indent, index))
        }
        chart.tiles.push(Tile {
            name: name.into(),
            class: class.trim().into(),
            value: value.unwrap_or_default().max(0.),
            children: Vec::new(),
            series,
        });
    }
    for index in (0..chart.tiles.len()).rev() {
        let tile = &chart.tiles[index];
        if !tile.children.is_empty() {
            chart.tiles[index].value = tile
                .children
                .iter()
                .map(|&child| chart.tiles[child].value)
                .sum()
        }
    }
    Ok(Diagram::Treemap(chart))
}

type Bounds = [f64; 4];

impl Treemap {
    // Pele layout.ts. Grow a row along the short side until the worst
    // aspect ratio would increase, then subtract that strip from the space.
    fn squarify(
        &self,
        indices: &[usize],
        [mut x, mut y, mut width, mut height]: Bounds,
        placed: &mut Vec<(usize, Bounds)>,
    ) {
        let mut shown: Vec<_> = indices
            .iter()
            .copied()
            .filter(|&index| self.tiles[index].value > 0.)
            .collect();
        let value = |index: usize| self.tiles[index].value;
        shown.sort_by(|&first, &second| value(second).total_cmp(&value(first)));
        let mut total: f64 = shown.iter().map(|&index| value(index)).sum();
        let mut remaining = shown.as_slice();
        while !remaining.is_empty() && width > 0. && height > 0. && total > 0. {
            let scale = width * height / total;
            let side = width.min(height);
            let largest = value(remaining[0]) * scale;
            if !largest.is_finite() || largest <= 0. {
                break;
            }
            let mut sum = largest;
            let mut worst = (side * side / largest).max(largest / (side * side));
            let mut count = 1;
            for &index in &remaining[1..] {
                let smallest = value(index) * scale;
                let next = sum + smallest;
                let ratio = (side * side * largest / (next * next))
                    .max(next * next / (side * side * smallest));
                if ratio > worst {
                    break;
                }
                sum = next;
                worst = ratio;
                count += 1;
            }
            let thickness = (sum / side).min(width.max(height));
            let mut offset = 0.;
            for (position, &index) in remaining[..count].iter().enumerate() {
                let length = if position + 1 == count {
                    side - offset
                } else {
                    value(index) * scale / thickness
                };
                let [left, top, span, rise] = if width >= height {
                    [x, y + offset, thickness, length]
                } else {
                    [x + offset, y, length, thickness]
                };
                let gap_x = if span > 5. { 2. } else { 0. };
                let gap_y = if rise > 5. { 2. } else { 0. };
                if span > 0. && rise > 0. {
                    placed.push((
                        index,
                        [
                            left + gap_x,
                            top + gap_y,
                            span - 2. * gap_x,
                            rise - 2. * gap_y,
                        ],
                    ))
                }
                offset += length;
                total -= value(index);
            }
            if width >= height {
                x += thickness;
                width -= thickness
            } else {
                y += thickness;
                height -= thickness
            }
            remaining = &remaining[count..];
        }
    }

    fn formatted(&self, value: f64) -> String {
        match self.value_format.as_str() {
            "$.1%" => format!("${:.1}%", value * 100.),
            "$0,0" | "," | "" => {
                let mut result = String::new();
                if self.value_format.starts_with('$') {
                    result.push('$')
                }
                let text = value.to_string();
                let whole = text.find('.').unwrap_or(text.len());
                for (index, digit) in text.chars().enumerate() {
                    if index > 0 && index < whole && (whole - index).is_multiple_of(3) {
                        result.push(',')
                    }
                    result.push(digit)
                }
                result
            }
            _ => value.to_string(),
        }
    }

    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("treemap");
        let pad = f64::from(self.padding);
        let mut placed = Vec::new();
        self.squarify(&self.roots, [pad, pad, 640., 400.], &mut placed);
        let mut cursor = 0;
        while cursor < placed.len() {
            let (index, [left, top, span, rise]) = placed[cursor];
            cursor += 1;
            let tile = &self.tiles[index];
            let leaf = tile.children.is_empty();
            let header = if rise >= 46. { 28. } else { 18. };
            let headed = span > 24. && rise >= header + 14.;
            let style = self.classes.get(&tile.class).cloned().unwrap_or_default();
            let ink = series(tile.series);
            let fill = style
                .fill
                .unwrap_or_else(|| translucent(ink, if leaf { 100 } else { 32 }));
            let class = if leaf { "pele-leaves" } else { "pele-sections" };
            let element = drawing.rect(class, [left, top, span, rise], 0., fill);
            if !tile.class.is_empty() {
                element.class.push(' ');
                element.class.push_str(&tile.class)
            }
            element.id = tile.name.clone();
            element.stroke = style.stroke;
            element.stroke_width = style.stroke_width.unwrap_or(1.);
            if !leaf {
                let bounds = if headed {
                    [left + 6., top + header, span - 12., rise - header - 6.]
                } else {
                    [left, top, span, rise]
                };
                self.squarify(&tile.children, bounds, &mut placed);
                if !headed {
                    continue;
                }
            }
            let color = style.color.unwrap_or(FG);
            let value = self.formatted(tile.value);
            let name_fits = width(&tile.name, 14.) + 8. <= span && rise >= 18.;
            let center = left + span / 2.;
            if name_fits {
                let baseline = top
                    + if leaf {
                        rise / 2. + if rise >= 42. { -4. } else { 5. }
                    } else {
                        header / 2. + 5.
                    };
                drawing.text("pele-label", center, baseline, &tile.name, 14., color);
            }
            if leaf && width(&value, 13.) + 6. < span && rise >= if name_fits { 42. } else { 18. } {
                drawing.text(
                    "pele-value",
                    center,
                    top + rise / 2. + if name_fits { 14. } else { 5. },
                    value,
                    13.,
                    color,
                );
            }
        }
        drawing.bounds(640. + 2. * pad, 400. + 2. * pad);
        drawing
    }
}
