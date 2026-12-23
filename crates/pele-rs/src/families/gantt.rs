use {
    super::*,
    crate::drawing::*,
    std::collections::{BTreeMap, BTreeSet},
};

const DAY: i64 = 86_400_000;

#[derive(Clone, Debug, PartialEq)]
pub struct GanttTask {
    pub id: String,
    pub name: String,
    pub section: usize,
    /// UTC milliseconds. A missing initial date uses the Unix epoch.
    pub start: i64,
    pub end: i64,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gantt {
    pub sections: Vec<String>,
    pub tasks: Vec<GanttTask>,
    pub format: String,
    pub axis_format: String,
    pub compact: bool,
}

fn day_number(year: i64, month: i64, day: i64) -> Option<i64> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let lengths = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=lengths[month as usize - 1]).contains(&day) {
        return None;
    }
    let years = year - 1;
    Some(
        years * 365 + years / 4 - years / 100
            + years / 400
            + lengths[..month as usize - 1].iter().sum::<i64>()
            + day
            - 719163,
    )
}

fn date(text: &str, format: &str) -> Option<i64> {
    let number = |field: &str| field.parse::<i64>().ok();
    match format {
        "X" | "x" => number(text).filter(|time| time.unsigned_abs() <= 400_000_000_000_000),
        "YYYY" => Some(day_number(number(text)?, 1, 1)? * DAY),
        "HH:mm" | "HH:mm:ss" => {
            let mut fields = text.split(':');
            let hours = number(fields.next()?)?;
            let minutes = number(fields.next()?)?;
            let seconds = number(fields.next().unwrap_or("0"))?;
            if !(0..24).contains(&hours)
                || !(0..60).contains(&minutes)
                || !(0..60).contains(&seconds)
                || fields.next().is_some()
            {
                return None;
            }
            Some((hours * 3600 + minutes * 60 + seconds) * 1000)
        }
        _ => {
            let mut fields = text.split(['-', '/']);
            let year = number(fields.next()?)?;
            let month = number(fields.next()?)?;
            let day = number(fields.next()?)?;
            if fields.next().is_some() {
                return None;
            }
            Some(day_number(year, month, day)? * DAY)
        }
    }
}

fn duration(text: &str) -> Option<i64> {
    let split = text.find(|character: char| character.is_ascii_alphabetic())?;
    let (value, unit) = text.split_at(split);
    let multiplier = match unit {
        "ms" => 1,
        "s" => 1000,
        "m" => 60000,
        "h" => 3600000,
        "d" => DAY,
        "w" => 7 * DAY,
        _ => return None,
    };
    value
        .parse::<i64>()
        .ok()?
        .checked_mul(multiplier)
        .filter(|value| (0..=3650000 * DAY).contains(value))
}

fn weekday(text: &str) -> Option<i64> {
    [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ]
    .iter()
    .position(|name| name.eq_ignore_ascii_case(text))
    .map(|day| day as i64)
}

#[derive(Default)]
struct Calendar {
    weekdays: BTreeSet<i64>,
    dates: BTreeSet<i64>,
    included: BTreeSet<i64>,
    steps: usize,
}

impl Calendar {
    fn extend(&mut self, line: &Statement, start: i64, mut end: i64) -> Result<i64, Error> {
        if self.weekdays.is_empty() && self.dates.is_empty() {
            return Ok(end);
        }
        let mut cursor = start + DAY;
        let limit = end + 10_000 * DAY;
        while cursor <= end {
            self.steps += 1;
            if self.steps > 1_000_000 || end > limit {
                return Err(line.error(ErrorKind::Limit, "calendar exclusion limit"));
            }
            let day = cursor.div_euclid(DAY);
            if !self.included.contains(&day)
                && (self.weekdays.contains(&(day + 4).rem_euclid(7)) || self.dates.contains(&day))
            {
                end += DAY
            }
            cursor += DAY;
        }
        Ok(end)
    }
}

struct Pending<'a> {
    line: &'a Statement,
    start: Option<&'a str>,
    end: &'a str,
}

pub(super) fn parse(lines: Vec<Statement>, config: Config) -> Result<Diagram, Error> {
    let mut chart = Gantt {
        sections: vec![String::new()],
        tasks: Vec::new(),
        format: "YYYY-MM-DD".into(),
        axis_format: String::new(),
        compact: config.compact,
    };
    let mut calendar = Calendar::default();
    let mut weekend = 6;
    let mut weekends = false;
    let mut inclusive = false;
    let mut pending = Vec::new();
    let mut ids = BTreeMap::new();
    let mut generated = 0;
    for line in &lines {
        let (key, body) = line.parts();
        match key {
            "section" => chart.sections.push(body.to_owned()),
            "dateFormat" => chart.format = body.into(),
            "axisFormat" => chart.axis_format = body.into(),
            "inclusiveEndDates" => inclusive = true,
            "weekend" => weekend = weekday(body).ok_or_else(|| line.syntax("invalid weekend"))?,
            "excludes" | "includes" => {
                for value in body.split([',', ' ']).filter(|part| !part.is_empty()) {
                    if value == "weekends" {
                        weekends = true
                    } else if let Some(day) = weekday(value) {
                        calendar.weekdays.insert(day);
                    } else if let Some(time) = date(value, &chart.format) {
                        let days = if key == "includes" {
                            &mut calendar.included
                        } else {
                            &mut calendar.dates
                        };
                        days.insert(time.div_euclid(DAY));
                    } else {
                        return Err(line.syntax("invalid calendar exclusion"));
                    }
                }
            }
            "tickInterval" | "weekday" | "todayMarker" | "click" | "class" | "classDef" => {}
            _ => {
                let (name, fields) = line
                    .text
                    .split_once(':')
                    .ok_or_else(|| line.syntax("expected task: dates"))?;
                let mut fields = fields.split(',').map(str::trim).peekable();
                let mut tags = Vec::new();
                while matches!(
                    fields.peek(),
                    Some(&("active" | "done" | "crit" | "milestone" | "vert"))
                ) {
                    tags.push(fields.next().unwrap().into())
                }
                let fields: Vec<_> = fields.collect();
                let (id, start, end) = match fields.as_slice() {
                    [id, start, end] => (Some(*id), Some(*start), *end),
                    [start, end] => (None, Some(*start), *end),
                    [end] => (None, None, *end),
                    _ => return Err(line.syntax("expected optional id, start and end")),
                };
                let id = id.map_or_else(
                    || {
                        generated += 1;
                        format!("task{generated}")
                    },
                    String::from,
                );
                ids.insert(id.clone(), pending.len());
                chart.tasks.push(GanttTask {
                    id,
                    name: name.trim().into(),
                    section: chart.sections.len() - 1,
                    start: 0,
                    end: 0,
                    tags,
                });
                pending.push(Pending { line, start, end });
            }
        }
    }
    if weekends {
        calendar.weekdays.extend([weekend, (weekend + 1) % 7]);
    }
    // Starts and ends are separate dependency vertices. An "until" can
    // use a later task's known start before that task's end is scheduled.
    let mut times = vec![None; 2 * pending.len()];
    let mut remaining = times.len();
    let mut work = 0;
    while remaining > 0 {
        let before = remaining;
        for (index, task) in pending.iter().enumerate() {
            work += 1;
            if work > 1_000_000 {
                return Err(task.line.error(ErrorKind::Limit, "schedule work limit"));
            }
            let references =
                |names: &str, ends: bool, times: &[Option<i64>]| -> Result<Option<i64>, Error> {
                    let mut result = None::<i64>;
                    for name in names.split_whitespace() {
                        let target = ids.get(name).ok_or_else(|| {
                            task.line
                                .error(ErrorKind::Semantic, "unknown task reference")
                        })?;
                        let Some(time) = times[target * 2 + usize::from(ends)] else {
                            return Ok(None);
                        };
                        result =
                            Some(result.map_or(time, |old| {
                                if ends { old.max(time) } else { old.min(time) }
                            }));
                    }
                    Ok(result)
                };
            let slot = 2 * index;
            if times[slot].is_none() {
                times[slot] = match task.start {
                    None if index == 0 => Some(0),
                    None => times[slot - 1],
                    Some(raw) if raw.starts_with("after ") => references(&raw[6..], true, &times)?,
                    Some(raw) => Some(
                        date(raw, &chart.format)
                            .ok_or_else(|| task.line.syntax("invalid start date"))?,
                    ),
                };
                if times[slot].is_some() {
                    remaining -= 1
                }
            }
            if times[slot + 1].is_some() {
                continue;
            }
            let Some(start) = times[slot] else { continue };
            let end = if let Some(ids) = task.end.strip_prefix("until ") {
                references(ids, false, &times)?
            } else if let Some(end) = date(task.end, &chart.format) {
                Some(end + if inclusive { DAY } else { 0 })
            } else if let Some(span) = duration(task.end) {
                Some(calendar.extend(task.line, start, start + span)?)
            } else {
                return Err(task.line.syntax("invalid end or duration"));
            };
            if let Some(end) = end {
                if end.unsigned_abs() > 400_000_000_000_000 {
                    return Err(task
                        .line
                        .error(ErrorKind::Limit, "date beyond supported range"));
                }
                times[slot + 1] = Some(end);
                remaining -= 1;
                chart.tasks[index].start = start;
                chart.tasks[index].end = end;
            }
        }
        if before == remaining {
            let index = times.iter().position(Option::is_none).unwrap() / 2;
            return Err(pending[index]
                .line
                .error(ErrorKind::Semantic, "cyclic task dependencies"));
        }
    }
    Ok(Diagram::Gantt(chart))
}

fn tick(time: i64, format: &str, axis: &str) -> String {
    if matches!(format, "X" | "x") {
        return time.to_string();
    }
    if format.starts_with("HH") {
        return format!(
            "{:02}:{:02}",
            time.div_euclid(3600000).rem_euclid(24),
            time.div_euclid(60000).rem_euclid(60)
        );
    }
    let day = time.div_euclid(DAY);
    let mut year = 1970 + (day as f64 / 365.2425).floor() as i64;
    year = year.clamp(1, 9999);
    while year > 1 && day_number(year, 1, 1).unwrap() > day {
        year -= 1
    }
    while year < 9999 && day_number(year + 1, 1, 1).unwrap() <= day {
        year += 1
    }
    if axis == "%y" {
        return format!("{:02}", year % 100);
    }
    if format == "YYYY" {
        return year.to_string();
    }
    let month = (1..=12)
        .rev()
        .find(|&month| day_number(year, month, 1).unwrap() <= day)
        .unwrap_or(1);
    format!(
        "{year:04}-{month:02}-{:02}",
        day - day_number(year, month, 1).unwrap() + 1
    )
}

impl Gantt {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("gantt");
        let first = self
            .tasks
            .iter()
            .map(|task| task.start.min(task.end))
            .min()
            .unwrap_or(0);
        let last = self
            .tasks
            .iter()
            .map(|task| task.end.max(task.start))
            .max()
            .unwrap_or(first);
        let span = (last - first).max(1);
        let x = |time: i64| 240. + (time - first) as f64 / span as f64 * 740.;
        let mut rows = Vec::new();
        let mut section = None;
        let mut lanes = Vec::new();
        let mut top = 10.;
        for task in &self.tasks {
            if section != Some(task.section) {
                top += lanes.len() as f64 * 42.;
                lanes.clear();
                section = Some(task.section);
                if !self.sections[task.section].is_empty() {
                    drawing.rect("pele-section", [0., top, 1020., 24.], 0., SURFACE);
                    drawing.text(
                        "pele-section-label",
                        120.,
                        top + 17.,
                        &self.sections[task.section],
                        14.,
                        FG,
                    );
                    top += 26.;
                }
            }
            let lane = if self.compact {
                lanes
                    .iter()
                    .position(|end| *end <= task.start)
                    .unwrap_or(lanes.len())
            } else {
                lanes.len()
            };
            if lane == lanes.len() {
                lanes.push(task.end)
            } else {
                lanes[lane] = task.end
            }
            rows.push(top + lane as f64 * 42. + 20.);
        }
        let bottom = top + lanes.len() as f64 * 42. + 10.;
        for index in 0..=6 {
            let time = first + span * index / 6;
            let position = 240. + 740. * index as f64 / 6.;
            drawing.line("pele-grid", [[position, 0.], [position, bottom]], BORDER);
            drawing.text(
                "pele-axis-label",
                position,
                bottom + 18.,
                tick(time, &self.format, &self.axis_format),
                12.,
                FG,
            );
        }
        for (task, y) in self.tasks.iter().zip(rows) {
            let has = |name: &str| task.tags.iter().any(|tag| tag == name);
            let ink = series(if has("crit") {
                3
            } else if has("done") {
                2
            } else if has("active") {
                1
            } else {
                0
            });
            let (start, end) = (x(task.start), x(task.end));
            let center = (start + end) / 2.;
            if has("vert") {
                drawing.line("pele-vert", [[center, 0.], [center, bottom]], ink)
            } else if has("milestone") {
                drawing
                    .add(
                        "pele-milestone",
                        center,
                        y,
                        Geometry::Path {
                            points: vec![[0., -10.], [10., 0.], [0., 10.], [-10., 0.]],
                            closed: true,
                        },
                        Some(ink),
                        None,
                    )
                    .id = task.id.clone();
            } else {
                drawing
                    .rect(
                        "pele-task",
                        [start.min(end), y - 11., (end - start).abs().max(1.), 22.],
                        3.,
                        ink,
                    )
                    .id = task.id.clone();
            }
            if self.compact {
                drawing.text("pele-label", center, y + 4., &task.name, 12., BG);
            } else {
                let lines = wrap(&task.name, 28);
                label(&mut drawing, &lines, 116., y - lines.len() as f64 * 10.);
            }
        }
        drawing.bounds(1024., bottom + 28.);
        drawing
    }
}
