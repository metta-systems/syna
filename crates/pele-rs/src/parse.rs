use {
    crate::{Diagram, Error, ErrorKind, Metadata, Model, Section, detect},
    std::collections::BTreeSet,
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PieOptions {
    pub hole: f64,
    pub position: f64,
    pub legend: String,
}

impl Default for PieOptions {
    fn default() -> Self {
        Self {
            hole: 0.,
            position: 0.75,
            legend: "right".into(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Prepared {
    pub body: String,
    title: String,
    options: PieOptions,
    config: crate::families::Config,
}

fn dimension(value: &str) -> Option<u32> {
    value
        .parse::<u32>()
        .ok()
        .filter(|value| *value > 0)
        .map(|value| value.min(4096))
}

// Read the block-style scalar keys consumed by the diagram renderers.
fn front_matter(header: &str, prepared: &mut Prepared) {
    let mut parents = Vec::new();
    for line in header.lines() {
        let indent = line.len() - line.trim_start().len();
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        while parents.last().is_some_and(|&(level, _)| level >= indent) {
            parents.pop();
        }
        let value = value.trim();
        if value.is_empty() {
            parents.push((indent, key));
            continue;
        }
        let value = value.trim_matches(['\'', '"']);
        match (parents.as_slice(), key) {
            ([(_, "config"), (_, "class")], "hierarchicalNamespaces") => {
                prepared.config.flat_namespaces = value == "false"
            }
            ([(_, "config"), (_, "class")], "hideEmptyMembersBox") => {
                prepared.config.hide_empty_members = value == "true"
            }
            ([], "displayMode") => prepared.config.compact = value == "compact",
            ([(_, "config"), (_, "gitGraph")], "mainBranchName") => {
                prepared.config.main_branch = value.into()
            }
            ([(_, "config"), (_, "gitGraph")], "mainBranchOrder") => {
                prepared.config.main_order = value.parse().ok()
            }
            ([(_, "config"), (_, "gitGraph")], "showBranches") => {
                prepared.config.hide_branches = value == "false"
            }
            ([(_, "config"), (_, "gitGraph")], "showCommitLabel") => {
                prepared.config.hide_commits = value == "false"
            }
            ([(_, "config"), (_, "gitGraph")], "parallelCommits") => {
                prepared.config.parallel = value == "true"
            }
            ([(_, "config"), (_, "sankey")], "showValues") => {
                prepared.config.sankey_values = value == "true"
            }
            ([(_, "config"), (_, "sankey")], "nodeWidth") => {
                prepared.config.node_width = dimension(value)
            }
            ([(_, "config"), (_, "sankey")], "nodePadding") => {
                prepared.config.node_padding = dimension(value)
            }
            ([(_, "config"), (_, "sankey"), (_, "nodeColors")], name) => {
                if let Some(ink) = crate::families::color(value) {
                    prepared.config.node_colors.insert(name.into(), ink);
                }
            }
            ([(_, "config"), (_, "radar")], "axisScaleFactor") => {
                prepared.config.radar_scale = value
                    .parse()
                    .ok()
                    .filter(|value| (0.0..=10.).contains(value))
            }
            ([(_, "config"), (_, "radar")], "curveTension") => {
                prepared.config.tension = value
                    .parse()
                    .ok()
                    .filter(|value| (0.0..=1.).contains(value))
            }
            ([(_, "config"), (_, "packet")], "bitsPerRow") => {
                prepared.config.packet.bits_per_row = value
                    .parse::<u32>()
                    .ok()
                    .filter(|bits| *bits > 0)
                    .unwrap_or(32)
                    .min(4096)
            }
            ([(_, "config"), (_, "packet")], "showBits") => {
                prepared.config.packet.show_bits = value != "false"
            }
            ([(_, "config"), (_, "packet")], "bitOrder") => {
                prepared.config.packet.descending = value == "descending"
            }
            ([(_, "config"), (_, "xyChart")], "showDataLabel") => {
                prepared.config.show_values = value == "true"
            }
            ([(_, "config"), (_, "xyChart")], "showDataLabelOutsideBar") => {
                prepared.config.outside = value == "true"
            }
            ([(_, "config"), (_, "xyChart")], "width") => prepared.config.width = dimension(value),
            ([(_, "config"), (_, "xyChart")], "height") => {
                prepared.config.height = dimension(value)
            }
            ([(_, "config"), (_, "quadrantChart")], "chartWidth") => {
                prepared.config.quadrant_width = dimension(value)
            }
            ([(_, "config"), (_, "quadrantChart")], "chartHeight") => {
                prepared.config.quadrant_height = dimension(value)
            }
            ([(_, "config"), (_, "treemap")], "valueFormat") => {
                prepared.config.value_format = value.into()
            }
            ([(_, "config"), (_, "treemap")], "diagramPadding") => {
                prepared.config.padding = dimension(value).unwrap_or_default().min(512)
            }
            ([(_, "config"), (_, "themeVariables"), (_, "xyChart")], "plotColorPalette") => {
                prepared.config.palette = value
                    .split(',')
                    .filter_map(|color| crate::families::color(color.trim()))
                    .collect()
            }
            ([], "title") => prepared.title = value.into(),
            ([(_, "config"), (_, "pie")], key) => match key {
                "legendPosition" => prepared.options.legend = value.into(),
                "donutHole" => {
                    prepared.options.hole = value
                        .parse()
                        .ok()
                        .filter(|number| (0.0..=0.9).contains(number))
                        .unwrap_or(0.)
                }
                "textPosition" => {
                    prepared.options.position = value
                        .parse()
                        .ok()
                        .filter(|number| (0.0..=1.0).contains(number))
                        .unwrap_or(0.75)
                }
                _ => {}
            },
            _ => {}
        }
    }
}

pub(crate) fn prepare(source: &str) -> Prepared {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut prepared = Prepared::default();
    let mut body = normalized.as_str();
    if let Some((opening, rest)) = body.split_once('\n')
        && opening.trim() == "---"
        && let Some(end) = rest
            .split_inclusive('\n')
            .scan(0, |offset, line| {
                let start = *offset;
                *offset += line.len();
                Some((start, line))
            })
            .find(|(_, line)| line.ends_with('\n') && line.trim_end() == opening.trim_end())
    {
        front_matter(&rest[..end.0], &mut prepared);
        body = &rest[end.0 + end.1.len()..];
        prepared
            .body
            .push_str(&"\n".repeat(normalized[..normalized.len() - body.len()].lines().count()));
    }
    let last_directive_end = body
        .rfind("}%%")
        .map_or(body.len(), |index| body.len() - index);
    while !body.is_empty() {
        let trimmed = body.trim_start_matches([' ', '\t']);
        if trimmed.len() > last_directive_end
            && let Some(directive) = trimmed.strip_prefix("%%{")
            && let Some((contents, rest)) = directive.split_once("}%%")
        {
            prepared
                .body
                .push_str(&"\n".repeat(contents.matches('\n').count()));
            body = rest;
            continue;
        }
        let (line, rest) = body.split_once('\n').unwrap_or((body, ""));
        if !trimmed.starts_with("%%") {
            prepared.body.push_str(line)
        }
        prepared.body.push('\n');
        body = rest;
    }
    prepared
}

fn keyword<'a>(input: &'a str, word: &str) -> Option<&'a str> {
    let rest = input.strip_prefix(word)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with("%%"))
        .then(|| rest.trim_start())
}

fn section(input: &str) -> Option<Section> {
    let mut characters = input.chars();
    let quote = characters.next()?;
    if !matches!(quote, '"' | '\'') {
        return None;
    }
    let mut label = String::new();
    loop {
        match characters.next()? {
            character if character == quote => break,
            '\\' => label.push(match characters.next()? {
                'b' => '\x08',
                'f' => '\x0c',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'v' => '\x0b',
                '0' => '\0',
                other => other,
            }),
            character => label.push(character),
        }
    }
    let raw = characters
        .as_str()
        .trim_start()
        .strip_prefix(':')?
        .split("%%")
        .next()?
        .trim();
    let unsigned = raw.strip_prefix('-').unwrap_or(raw);
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let valid = match unsigned.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(unsigned) && (unsigned == "0" || !unsigned.starts_with('0')),
    };
    valid.then_some(Section {
        label,
        value: raw.parse().ok()?,
    })
}

pub fn parse(source: &str) -> Result<Model, Error> {
    if source.encode_utf16().count() > 50_000 {
        return Err(Error {
            kind: ErrorKind::Limit,
            line: 1,
            message: "diagram exceeds 50000 UTF-16 units",
        });
    }
    let prepared = prepare(source);
    let mut metadata = Metadata {
        title: prepared.title,
        ..Metadata::default()
    };
    let mut lines = prepared.body.lines().enumerate();
    let (index, header) = lines
        .find(|(_, line)| !line.trim().is_empty())
        .unwrap_or_default();
    let family = detect::detect(header).map(|detected| detected.diagram_type);
    if let Some(name) = family.filter(|name| crate::families::supports(name)) {
        let diagram = crate::families::parse(
            name,
            index + 1,
            header.trim(),
            lines,
            &mut metadata,
            prepared.config,
        )?;
        return Ok(Model {
            metadata,
            diagram,
            options: prepared.options,
        });
    }
    let Some(name @ ("info" | "pie")) = family else {
        return Err(Error {
            kind: ErrorKind::UnsupportedDiagram,
            line: index + 1,
            message: "unsupported diagram",
        });
    };
    let rest = keyword(header.trim_start(), name).ok_or(Error {
        kind: ErrorKind::Syntax,
        line: index + 1,
        message: "invalid diagram header",
    })?;
    let show_data = name == "pie" && keyword(rest, "showData").is_some();
    let mut pending = Some((
        index,
        if show_data {
            keyword(rest, "showData").unwrap()
        } else {
            rest
        },
    ));
    let mut allow_info = name == "info";
    let mut sections = Vec::new();
    let mut seen = BTreeSet::new();
    let mut sum = 0.0_f64;
    while let Some((index, line)) = pending.take().or_else(|| lines.next()) {
        let error = |kind, message| Error {
            kind,
            line: index + 1,
            message,
        };
        let mut text = line.trim();
        if text.is_empty() || text.starts_with("%%") {
            continue;
        }
        if allow_info {
            allow_info = false;
            text = keyword(text, "showInfo").unwrap_or(text);
            if text.is_empty() || text.starts_with("%%") {
                continue;
            }
        }
        if metadata.consume(text, &mut lines, index + 1)? {
            continue;
        }
        if name == "pie" {
            let section = section(text).ok_or_else(|| {
                error(
                    ErrorKind::Syntax,
                    "expected a quoted label and numeric value",
                )
            })?;
            if !section.value.is_finite() || section.value < 0. {
                return Err(error(ErrorKind::Semantic, "invalid pie value"));
            }
            if seen.insert(section.label.clone()) {
                sum += section.value;
                if !sum.is_finite() {
                    return Err(error(ErrorKind::Limit, "pie total exceeds numeric range"));
                }
                sections.push(section);
            }
        } else {
            return Err(error(ErrorKind::Syntax, "expected diagram metadata"));
        }
    }
    let diagram = if name == "pie" {
        Diagram::Pie {
            show_data,
            sections,
        }
    } else {
        Diagram::Info
    };
    Ok(Model {
        metadata,
        diagram,
        options: prepared.options,
    })
}

fn single(text: &str) -> String {
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

impl Metadata {
    pub(crate) fn consume<'a>(
        &mut self,
        text: &'a str,
        lines: &mut impl Iterator<Item = (usize, &'a str)>,
        line: usize,
    ) -> Result<bool, Error> {
        let error = |kind, message| Error {
            kind,
            line,
            message,
        };
        let content = text.split("%%").next().unwrap().trim_end();
        if let Some(title) = keyword(content, "title") {
            if !title.is_empty() {
                self.title = single(title)
            }
        } else if let Some(title) = content
            .strip_prefix("accTitle")
            .and_then(|rest| rest.trim_start().strip_prefix(':'))
        {
            self.acc_title = single(title);
        } else if let Some(description) = content.strip_prefix("accDescr") {
            let description = description.trim_start();
            if let Some(value) = description.strip_prefix(':') {
                self.acc_descr = single(value);
            } else if let Some(mut part) = description.strip_prefix('{') {
                let mut parts = Vec::new();
                loop {
                    if let Some((last, tail)) = part.split_once('}') {
                        if !tail.trim().is_empty() && !tail.trim_start().starts_with("%%") {
                            return Err(error(
                                ErrorKind::Syntax,
                                "unexpected text after description",
                            ));
                        }
                        parts.push(last.trim());
                        break;
                    }
                    parts.push(part.trim());
                    part = lines
                        .next()
                        .ok_or_else(|| error(ErrorKind::Syntax, "unclosed description"))?
                        .1;
                }
                self.acc_descr = parts
                    .into_iter()
                    .filter(|line| !line.is_empty())
                    .map(single)
                    .collect::<Vec<_>>()
                    .join("\n");
            } else {
                return Err(error(ErrorKind::Syntax, "invalid description"));
            }
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}
