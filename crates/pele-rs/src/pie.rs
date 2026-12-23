use {
    crate::{Model, Section, drawing::*, metrics::width},
    core::f64::consts::{PI, TAU},
};

const RADIUS: f64 = 120.;
const ROW: f64 = 26.;

impl Model {
    pub(crate) fn pie(&self, sections: &[Section], show_data: bool) -> Drawing {
        let total: f64 = sections.iter().map(|section| section.value).sum();
        let mut legend = Drawing::new("pie");
        let mut legend_width = 0_f64;
        let mut paths = Drawing::new("pie");
        let mut labels = Drawing::new("pie");
        let mut angle = 0.;
        let mut outside: Vec<(f64, f64, f64)> = Vec::new();
        for (index, section) in sections.iter().enumerate() {
            let color = series(index);
            let label = if show_data {
                format!("{} [{}]", section.label, section.value)
            } else {
                section.label.clone()
            };
            let advance = width(&label, 14.);
            legend_width = legend_width.max(advance + 20.);
            let top = index as f64 * ROW;
            legend
                .rect("pele-legend-item", [0., top + 7., 12., 12.], 2., color)
                .id = section.label.clone();
            legend.text("pele-label", 20. + advance / 2., top + 18., label, 14., FG);
            let share = if total > 0. {
                section.value / total
            } else {
                0.
            };
            // Pele omits sub-percent slices, keeping their legend entries.
            if share < 0.01 {
                continue;
            }
            let end = angle + TAU * share;
            let mut middle = (angle + end) / 2.;
            paths
                .add(
                    "pele-slice",
                    0.,
                    0.,
                    Geometry::Sector {
                        outer: RADIUS,
                        inner: RADIUS * self.options.hole,
                        start: angle,
                        end,
                    },
                    Some(color),
                    Some(BG),
                )
                .id = section.label.clone();
            angle = end;
            let text = format!("{}%", (share * 100.).round());
            let advance = width(&text, 14.);
            let mut radius = RADIUS * self.options.position;
            let narrow = share < 0.5 && 2. * radius * (share * PI).sin() < advance + 6.;
            if narrow {
                radius = RADIUS + 14.;
                for _ in 0..360 {
                    if outside.iter().all(|&(other_x, other_y, other_width)| {
                        (middle.sin() * radius - other_x).abs() >= (advance + other_width) / 2. + 2.
                            || (-middle.cos() * radius - other_y).abs() >= 16.
                    }) {
                        break;
                    }
                    middle += 2. / radius;
                }
                outside.push((middle.sin() * radius, -middle.cos() * radius, advance));
            }
            let ink = if narrow || matches!(index % 8, 1 | 2 | 4 | 5) {
                FG
            } else {
                BG
            };
            labels.text(
                "pele-slice-labels",
                middle.sin() * radius,
                -middle.cos() * radius + 4.9,
                text,
                14.,
                ink,
            );
        }
        if paths.elements.is_empty() {
            paths.add(
                "pele-slice",
                0.,
                0.,
                Geometry::Circle { radius: RADIUS },
                None,
                Some(BORDER),
            );
        }
        let diameter = if outside.is_empty() { 240_f64 } else { 296_f64 };
        let legend_height = sections.len() as f64 * ROW;
        let stacked_width = diameter.max(legend_width);
        let side_height = diameter.max(legend_height);
        let (width, height, chart_x, chart_y, legend_x, legend_y) =
            match self.options.legend.as_str() {
                _ if sections.is_empty() => {
                    (diameter, diameter, diameter / 2., diameter / 2., 0., 0.)
                }
                "top" | "bottom" => {
                    let top = self.options.legend == "top";
                    (
                        stacked_width,
                        diameter + 20. + legend_height,
                        stacked_width / 2.,
                        diameter / 2. + if top { legend_height + 20. } else { 0. },
                        (stacked_width - legend_width) / 2.,
                        if top { 0. } else { diameter + 20. },
                    )
                }
                "center" => (
                    stacked_width,
                    side_height,
                    stacked_width / 2.,
                    side_height / 2.,
                    (stacked_width - legend_width) / 2.,
                    (side_height - legend_height) / 2.,
                ),
                _ => {
                    let left = self.options.legend == "left";
                    (
                        diameter + 32. + legend_width,
                        side_height,
                        diameter / 2. + if left { legend_width + 32. } else { 0. },
                        side_height / 2.,
                        if left { 0. } else { diameter + 32. },
                        (side_height - legend_height) / 2.,
                    )
                }
            };

        paths.elements.extend(labels.elements);
        for element in &mut paths.elements {
            element.x += chart_x;
            element.y += chart_y;
        }
        for element in &mut legend.elements {
            element.x += legend_x;
            element.y += legend_y;
        }
        paths.elements.extend(legend.elements);
        paths.bounds(width, height);
        paths
    }
}
