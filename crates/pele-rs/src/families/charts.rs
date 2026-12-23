use {
    super::*,
    crate::{drawing::*, metrics::width},
};

pub(super) fn packet(mut packet: Packet, statements: Vec<Statement>) -> Result<Diagram, Error> {
    let mut next = 0u32;
    let mut expansion = 0;
    for statement in statements {
        let invalid = || statement.syntax("expected a bit, range or +length and quoted label");
        let (range, label) = statement.text.split_once(':').ok_or_else(invalid)?;
        let label = label
            .trim()
            .strip_prefix('"')
            .and_then(|label| label.strip_suffix('"'))
            .ok_or_else(invalid)?;
        let number = |value: &str| value.trim().parse::<u32>().map_err(|_| invalid());
        let (start, end) = if let Some(bits) = range.strip_prefix('+') {
            let bits = number(bits)?;
            if bits == 0 {
                return Err(statement.error(ErrorKind::Semantic, "zero length field"));
            }
            (next, next.checked_add(bits - 1).ok_or_else(invalid)?)
        } else if let Some((start, end)) = range.split_once('-') {
            (number(start)?, number(end)?)
        } else {
            let bit = number(range)?;
            (bit, bit)
        };
        if start != next || end < start {
            return Err(statement.error(
                ErrorKind::Semantic,
                "packet fields must be contiguous and ordered",
            ));
        }
        let rows = end / packet.bits_per_row;
        expansion += (rows - start / packet.bits_per_row) as u64 * (label.len() as u64 + 1);
        if rows >= 10000 || expansion > 1_000_000 {
            return Err(statement.error(ErrorKind::Limit, "packet exceeds layout limits"));
        }
        next = end + 1;
        packet.fields.push(Field {
            start,
            end,
            label: label.into(),
        });
    }
    Ok(Diagram::Packet(packet))
}

pub(super) fn kanban(statements: Vec<Statement>) -> Result<Diagram, Error> {
    let mut columns: Vec<Column> = Vec::new();
    let base = statements.first().map_or(0, |line| line.indent);
    for statement in statements {
        let (node, attributes) = statement
            .text
            .split_once("@{")
            .map_or((statement.text.as_str(), None), |(node, rest)| {
                (node, Some(rest))
            });
        let (id, label) = if let Some((id, label)) = node.trim().split_once('[') {
            (
                id,
                label
                    .strip_suffix(']')
                    .ok_or_else(|| statement.syntax("unclosed card"))?,
            )
        } else {
            (node, node)
        };
        let mut card = Card {
            id: id.trim().into(),
            label: label.trim_matches('"').into(),
            ticket: String::new(),
            priority: String::new(),
            assigned: String::new(),
        };
        if let Some(attributes) = attributes {
            for entry in attributes
                .strip_suffix('}')
                .ok_or_else(|| statement.syntax("unclosed card metadata"))?
                .split(',')
            {
                let (key, value) = entry
                    .split_once(':')
                    .ok_or_else(|| statement.syntax("expected card attribute"))?;
                let value = value.trim().trim_matches(['\'', '"']).to_string();
                match key.trim() {
                    "assigned" => card.assigned = value,
                    "ticket" => card.ticket = value,
                    "priority" => card.priority = value,
                    _ => {}
                }
            }
        }
        if statement.indent < base {
            return Err(statement.error(ErrorKind::Semantic, "card outside column"));
        }
        if statement.indent == base {
            columns.push(Column {
                header: card,
                cards: Vec::new(),
            })
        } else {
            columns.last_mut().unwrap().cards.push(card)
        }
    }
    Ok(Diagram::Kanban(columns))
}

pub(super) fn periods(
    statements: Vec<Statement>,
    journey: bool,
    vertical: bool,
) -> Result<Diagram, Error> {
    let mut periods: Vec<Period> = Vec::new();
    let mut tasks = Vec::new();
    let mut section = String::new();
    let mut repeated = 0;
    for statement in statements {
        if let Some(name) = statement.text.strip_prefix("section ") {
            section = name.trim().to_owned();
            continue;
        }
        let mut parts = statement.text.split(':').map(str::trim);
        let label = parts.next().unwrap();
        repeated += section.len();
        if repeated > 1_000_000 {
            return Err(statement.error(ErrorKind::Limit, "section expansion too large"));
        }
        if journey {
            let score = parts
                .next()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite())
                .ok_or_else(|| statement.syntax("expected task score"))?;
            let actors = parts
                .next()
                .unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(String::from)
                .collect();
            tasks.push(Task {
                section: section.clone(),
                label: label.into(),
                score,
                actors,
            });
        } else {
            if !label.is_empty() {
                periods.push(Period {
                    section: section.clone(),
                    label: label.into(),
                    events: Vec::new(),
                })
            }
            let current = periods
                .last_mut()
                .ok_or_else(|| statement.error(ErrorKind::Semantic, "event without a period"))?;
            current
                .events
                .extend(parts.filter(|event| !event.is_empty()).map(String::from));
        }
    }
    Ok(if journey {
        Diagram::Journey(tasks)
    } else {
        Diagram::Timeline { vertical, periods }
    })
}

pub(super) fn draw_packet(packet: &Packet) -> Drawing {
    let mut drawing = Drawing::new("packet");
    let bits = packet.bits_per_row;
    let mut top = 0.;
    let mut row = 0;
    let mut pieces = Vec::new();
    let mut row_height = 0_f64;
    let numbers = if packet.show_bits { 20. } else { 0. };
    for field in &packet.fields {
        let mut start = field.start;
        while start <= field.end {
            let end = field.end.min((row + 1) * bits - 1);
            let count = end - start + 1;
            let position = if packet.descending {
                bits - count - start % bits
            } else {
                start % bits
            };
            let lines = wrap(&field.label, (count * 3) as usize);
            row_height = row_height.max(lines.len() as f64 * 20. + 16.);
            pieces.push((position, count, start, end, lines));
            if end % bits == bits - 1 || end == packet.fields.last().unwrap().end {
                for (position, count, first, last, lines) in pieces.drain(..) {
                    let left = f64::from(position) * 32.;
                    let span = f64::from(count) * 32. - 2.;
                    drawing
                        .rect(
                            "pele-packet-fields",
                            [left, top + numbers, span, row_height],
                            3.,
                            SURFACE,
                        )
                        .stroke = Some(BORDER);
                    label(
                        &mut drawing,
                        &lines,
                        left + span / 2.,
                        top + numbers + (row_height - lines.len() as f64 * 20.) / 2.,
                    );
                    if packet.show_bits {
                        let (first, last) = if packet.descending {
                            (last, first)
                        } else {
                            (first, last)
                        };
                        drawing.text(
                            "pele-packet-bits",
                            left + 17.,
                            top + 14.,
                            first.to_string(),
                            11.,
                            FG,
                        );
                        if first != last {
                            drawing.text(
                                "pele-packet-bits",
                                left + span - 17.,
                                top + 14.,
                                last.to_string(),
                                11.,
                                FG,
                            );
                        }
                    }
                }
                top += row_height + numbers + 5.;
                row += 1;
                row_height = 0.;
            }
            start = end + 1;
        }
    }
    drawing.bounds(f64::from(bits) * 32., top);
    drawing
}

pub(super) fn board(columns: &[Column]) -> Drawing {
    let mut drawing = Drawing::new("kanban");
    let mut height = 0_f64;
    for (index, column) in columns.iter().enumerate() {
        let left = index as f64 * 252.;
        let mut top = 0.;
        let header = wrap(&column.header.label, 22);
        let header_height = header.len() as f64 * 20. + 16.;
        drawing
            .rect(
                "pele-cluster",
                [left, top, 240., header_height],
                5.,
                SURFACE,
            )
            .id = column.header.id.clone();
        drawing.rect("pele-priority", [left, top, 240., 3.], 1., series(index));
        label(&mut drawing, &header, left + 105., 8.);
        drawing.text(
            "pele-count",
            left + 220.,
            24.,
            column.cards.len().to_string(),
            14.,
            MUTED,
        );
        top += header_height + 8.;
        for card in &column.cards {
            let lines = wrap(&card.label, 23);
            let detail = wrap(
                &[
                    card.ticket.as_str(),
                    card.assigned.as_str(),
                    card.priority.as_str(),
                ]
                .join(" "),
                25,
            );
            let card_height = 20. + (lines.len() + detail.len()) as f64 * 20.;
            drawing
                .rect("pele-node", [left + 8., top, 224., card_height], 4., BG)
                .id = card.id.clone();
            drawing.elements.last_mut().unwrap().stroke = Some(BORDER);
            if !card.priority.is_empty() {
                drawing.rect(
                    "pele-priority",
                    [left + 8., top, 4., card_height],
                    2.,
                    series(match card.priority.as_str() {
                        "Very High" => 3,
                        "High" => 1,
                        "Low" => 2,
                        _ => 0,
                    }),
                );
            }
            label(&mut drawing, &lines, left + 120., top + 10.);
            for (row, line) in detail.iter().enumerate() {
                drawing.text(
                    "pele-ticket",
                    left + 120.,
                    top + 26. + (lines.len() + row) as f64 * 20.,
                    line,
                    12.,
                    MUTED,
                );
            }
            top += card_height + 8.;
        }
        height = height.max(top);
    }
    drawing.bounds(columns.len() as f64 * 252., height);
    drawing
}

pub(super) fn timeline(vertical: bool, periods: &[Period]) -> Drawing {
    let mut drawing = Drawing::new("timeline");
    let mut offset = 0.;
    let mut right = 0_f64;
    let mut bottom = 0_f64;
    let mut previous = None;
    let mut section_index = 0;
    for (index, period) in periods.iter().enumerate() {
        if index > 0 && periods[index - 1].section != period.section {
            section_index += 1;
        }
        let color = series(if period.section.is_empty() {
            index
        } else {
            section_index
        });
        let left = if vertical { 0. } else { offset };
        let mut top = if vertical { offset } else { 0. };
        if !period.section.is_empty() {
            let section = wrap(&period.section, 22);
            label(&mut drawing, &section, left + 108., top);
            top += section.len() as f64 * 20. + 8.;
        }
        let lines = wrap(&period.label, 20);
        let height = lines.len() as f64 * 20. + 16.;
        drawing
            .rect("pele-node", [left, top, 216., height], 5., SURFACE)
            .stroke = Some(color);
        label(&mut drawing, &lines, left + 108., top + 8.);
        let marker = if vertical {
            [left + 236., top + height / 2.]
        } else {
            [left + 108., top + height + 20.]
        };
        if let Some(last) = previous {
            drawing.line("pele-axis", [last, marker], BORDER)
        }
        previous = Some(marker);
        drawing.add(
            "pele-dot",
            marker[0],
            marker[1],
            Geometry::Circle { radius: 5. },
            Some(color),
            None,
        );
        let event_left = if vertical { left + 256. } else { left };
        let mut event_top = if vertical { top } else { marker[1] + 20. };
        for event in &period.events {
            let lines = wrap(event, 22);
            let event_height = lines.len() as f64 * 20. + 16.;
            drawing.rect(
                "pele-node",
                [event_left, event_top, 216., event_height],
                4.,
                SURFACE,
            );
            drawing.rect(
                "pele-edge",
                [event_left, event_top, 3., event_height],
                1.,
                color,
            );
            label(&mut drawing, &lines, event_left + 108., event_top + 8.);
            event_top += event_height + 8.;
        }
        bottom = bottom.max(event_top).max(top + height);
        right = right.max(event_left + 216.);
        offset = if vertical { bottom + 20. } else { right + 20. };
    }
    drawing.bounds(right, bottom);
    drawing
}

pub(super) fn journey(tasks: &[Task]) -> Drawing {
    let mut drawing = Drawing::new("journey");
    let mut actors = std::collections::BTreeMap::new();
    let mut height = 0_f64;
    let mut span = 0_f64;
    let mut base = 0_f64;
    let mut centers = Vec::new();
    for (index, task) in tasks.iter().enumerate() {
        let column = 164_f64.max(task.actors.len() as f64 * 14. + 12.);
        let center = span + column / 2.;
        centers.push(center);
        let header = wrap(&task.section, 17);
        label(&mut drawing, &header, center, 0.);
        let top = header.len() as f64 * 20. + 8.;
        let lines = wrap(&task.label, 16);
        let card_height = lines.len() as f64 * 20. + 24.;
        drawing
            .rect("pele-node", [span, top, column, card_height], 5., SURFACE)
            .stroke = Some(series(index));
        label(&mut drawing, &lines, center, top + 12.);
        for (position, actor) in task.actors.iter().enumerate() {
            let next = actors.len();
            let color = series(*actors.entry(actor).or_insert(next));
            drawing.add(
                "pele-actor",
                span + 12. + position as f64 * 14.,
                top + card_height,
                Geometry::Circle { radius: 5. },
                Some(color),
                None,
            );
        }
        base = base.max(top + card_height + 30.);
        span += column + 12.;
    }
    drawing.line(
        "pele-axis",
        [[0., base + 156.], [span.max(1.), base + 156.]],
        LINE,
    );
    for (task, center) in tasks.iter().zip(centers) {
        let middle = base + 26. * (5. - task.score.clamp(0., 5.));
        drawing.line(
            "pele-stems",
            [[center, base - 16.], [center, middle]],
            BORDER,
        );
        drawing.add(
            "pele-face",
            center,
            middle,
            Geometry::Circle { radius: 11. },
            Some(BG),
            Some(FG),
        );
        for offset in [-3.6, 3.6] {
            drawing.add(
                "pele-dot",
                center + offset,
                middle - 3.,
                Geometry::Circle { radius: 1.3 },
                Some(FG),
                None,
            );
        }
        let bend = (task.score - 3.).signum() * 2.;
        drawing.line(
            "pele-journey-score",
            [
                [center - 5., middle + 4. - bend],
                [center, middle + 4. + bend],
                [center + 5., middle + 4. - bend],
            ],
            FG,
        );
    }
    for (name, index) in actors {
        let advance = width(name, 14.);
        drawing.add(
            "pele-actor",
            6.,
            base + 174. + height,
            Geometry::Circle { radius: 5. },
            Some(series(index)),
            None,
        );
        drawing.text(
            "pele-legend-item",
            20. + advance / 2.,
            base + 179. + height,
            name,
            14.,
            FG,
        );
        span = span.max(advance + 20.);
        height += 20.;
    }
    drawing.bounds(span, base + height + 164.);
    drawing
}
