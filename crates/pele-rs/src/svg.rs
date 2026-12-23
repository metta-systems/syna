use {
    crate::{Model, Rendered, drawing::*},
    core::{
        f64::consts::{PI, TAU},
        fmt::Write,
    },
};

fn escape(text: &str) -> String {
    let mut output = String::new();
    for character in text.chars() {
        match character {
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '&' => output.push_str("&amp;"),
            '"' => output.push_str("&quot;"),
            '\t' | '\r' | '\n' => output.push(character),
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => output.push('\u{fffd}'),
            _ => output.push(character),
        }
    }
    output
}

fn point(angle: f64, radius: f64) -> String {
    format!("{:.3},{:.3}", angle.sin() * radius, -angle.cos() * radius)
}

fn slice(start: f64, end: f64, inner: f64, outer_radius: f64) -> String {
    if end - start >= TAU - 1e-9 {
        let ring = |radius: f64, sweep: u8| {
            format!(
                "M0,-{radius}A{radius},{radius} 0 1 {sweep} 0,{radius}A{radius},{radius} 0 1 {sweep} 0,-{radius}Z"
            )
        };
        let mut path = ring(outer_radius, 1);
        if inner > 0. {
            path.push_str(&ring(inner, 0))
        }
        return path;
    }
    let large = u8::from(end - start > PI);
    let outer = format!(
        "{}A{outer_radius},{outer_radius} 0 {large} 1 {}",
        point(start, outer_radius),
        point(end, outer_radius)
    );
    if inner <= 0. {
        return format!("M0,0L{outer}Z");
    }
    format!(
        "M{outer}L{}A{inner},{inner} 0 {large} 0 {}Z",
        point(end, inner),
        point(start, inner)
    )
}

impl Model {
    pub fn render(&self) -> Rendered {
        self.drawing().render()
    }
}

impl Drawing {
    pub fn render(&self) -> Rendered {
        let (width, height, family) = (self.width, self.height, self.family);
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" class="pele pele-{family}" role="graphics-document document" aria-roledescription="{family}" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="sans-serif">"#
        );
        if !self.metadata.acc_title.is_empty() {
            write!(svg, "<title>{}</title>", escape(&self.metadata.acc_title)).unwrap()
        }
        if !self.metadata.acc_descr.is_empty() {
            write!(svg, "<desc>{}</desc>", escape(&self.metadata.acc_descr)).unwrap()
        }
        for element in &self.elements {
            let tag = match element.geometry {
                Geometry::Rect { .. } => "rect",
                Geometry::Text { .. } => "text",
                Geometry::Circle { .. } => "circle",
                _ => "path",
            };
            write!(
                svg,
                r#"<{tag} class="{}" transform="translate({:.3} {:.3})""#,
                escape(&element.class),
                element.x,
                element.y
            )
            .unwrap();
            if !element.id.is_empty() {
                write!(svg, r#" data-id="{}""#, escape(&element.id)).unwrap()
            }
            if element.stroke.is_some() && element.stroke_width != 1. {
                write!(svg, r#" stroke-width="{}""#, element.stroke_width).unwrap();
            }
            for (name, paint) in [("fill", element.fill), ("stroke", element.stroke)] {
                if let Some(ink) = paint {
                    if ink.rgba & 255 != 255 {
                        write!(
                            svg,
                            r#" {name}-opacity="{:.4}""#,
                            f64::from(ink.rgba & 255) / 255.
                        )
                        .unwrap();
                    }
                    if ink.variable.is_empty() {
                        write!(svg, r##" {name}="#{:06x}""##, ink.rgba >> 8).unwrap();
                        continue;
                    }
                    write!(
                        svg,
                        r#" {name}="var({0},#{1:06x})""#,
                        escape(ink.variable),
                        ink.rgba >> 8
                    )
                    .unwrap();
                } else if name == "fill" {
                    svg.push_str(" fill=\"none\"")
                }
            }
            match &element.geometry {
                Geometry::Rect {
                    width,
                    height,
                    radius,
                } => write!(svg, r#" width="{width}" height="{height}" rx="{radius}" style="rx:var(--pele-radius,{radius}px)"/>"#),
                Geometry::Circle { radius } => write!(svg, r#" r="{radius}"/>"#),
                Geometry::Text { value, size, bold } => write!(
                    svg,
                    r#" font-size="{size}" font-weight="{}" text-anchor="middle">{}</text>"#,
                    if *bold { 700 } else { 400 },
                    escape(value)
                ),
                Geometry::Sector {
                    outer,
                    inner,
                    start,
                    end,
                } => write!(svg, r#" d="{}"/>"#, slice(*start, *end, *inner, *outer)),
                Geometry::Path { points, closed } => {
                    svg.push_str(" d=\"M");
                    for [x, y] in points {
                        write!(svg, "{x:.3},{y:.3} ").unwrap()
                    }
                    if *closed {
                        svg.push('Z')
                    }
                    svg.write_str("\"/>")
                }
            }
            .unwrap();
        }
        svg.push_str("</svg>");
        Rendered { svg, width, height }
    }
}
