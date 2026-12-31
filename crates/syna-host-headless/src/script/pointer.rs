use {
    super::{Duration, KdlEntry, KdlNode, Step, number, string},
    crate::PointerSample,
    syna_input::{Button, PenData, PenTool, PointerChange, PointerKind},
};

fn unsigned(entry: &KdlEntry) -> Result<u64, String> {
    entry
        .value()
        .as_integer()
        .and_then(|value| value.try_into().ok())
        .ok_or_else(|| "expected unsigned integer".into())
}

fn sample(device: &str, offset: Duration, entries: &[KdlEntry]) -> Result<PointerSample, String> {
    let [x, y, properties @ ..] = entries else {
        return Err("expected x and y".into());
    };
    if x.name().is_some() || y.name().is_some() {
        return Err("expected positional coordinates".into());
    }
    let position = [number(x)? as f32, number(y)? as f32];
    if !position.iter().all(|value| value.is_finite()) {
        return Err("invalid pointer coordinates".into());
    }
    let mut pen = PenData::default();
    let mut width = None;
    let mut height = None;
    let mut tilt_x = None;
    let mut tilt_y = None;
    for (index, entry) in properties.iter().enumerate() {
        let name = entry.name().ok_or("expected named measurement")?.value();
        if properties[..index]
            .iter()
            .any(|previous| previous.name() == entry.name())
        {
            return Err(format!("duplicate {name}"));
        }
        let axis = |min: f32, max: f32| -> Result<Option<f32>, String> {
            let value = number(entry)? as f32;
            if !(min..=max).contains(&value) {
                return Err(format!("invalid {name}"));
            }
            Ok(Some(value))
        };
        match (device, name) {
            ("pen" | "touch", "pressure") => pen.pressure = axis(0., 1.)?,
            ("pen" | "touch", "width") => width = axis(0., f32::MAX)?,
            ("pen" | "touch", "height") => height = axis(0., f32::MAX)?,
            ("pen", "tilt-x") => tilt_x = axis(-90., 90.)?,
            ("pen", "tilt-y") => tilt_y = axis(-90., 90.)?,
            ("pen", "twist") => pen.twist = axis(0., 360_f32.next_down())?,
            ("pen", "tangential-pressure") => pen.tangential_pressure = axis(-1., 1.)?,
            ("pen", "distance") => pen.distance = axis(0., f32::MAX)?,
            ("pen", "tool") => {
                pen.tool = match string(entry)?.as_str() {
                    "pen" => PenTool::Pen,
                    "brush" => PenTool::Brush,
                    "airbrush" => PenTool::Airbrush,
                    "eraser" => PenTool::Eraser,
                    "other" => PenTool::Other,
                    _ => return Err("unknown pen tool".into()),
                }
            }
            _ => return Err(format!("unsupported {device} measurement {name}")),
        }
    }
    let pair = |first, second| match (first, second) {
        (Some(first), Some(second)) => Ok(Some([first, second])),
        (None, None) => Ok(None),
        _ => Err("provide both dimensions or both tilt axes"),
    };
    pen.contact = pair(width, height)?;
    pen.tilt = pair(tilt_x, tilt_y)?;
    let kind = match device {
        "pen" => PointerKind::Pen(pen),
        "touch" => PointerKind::Touch {
            contact: pen.contact,
            pressure: pen.pressure,
        },
        "mouse" => PointerKind::Mouse,
        _ => return Err("unknown pointer device".into()),
    };
    Ok(PointerSample {
        offset,
        position,
        kind,
    })
}

pub(super) fn parse(node: &KdlNode) -> Result<Step, String> {
    let [device, id, phase, rest @ ..] = node.entries() else {
        return Err("expected device, ID and phase".into());
    };
    let typed = |node: &KdlNode| {
        node.ty().is_some() || node.entries().iter().any(|entry| entry.ty().is_some())
    };
    if typed(node)
        || node.entries()[..3]
            .iter()
            .any(|entry| entry.name().is_some())
    {
        return Err("invalid pointer arguments".into());
    }
    let device = string(device)?;
    let id = unsigned(id)?;
    let change = match string(phase)?.as_str() {
        "down" => PointerChange::Down(Button::Primary),
        "move" => PointerChange::Move,
        "up" => PointerChange::Up(Button::Primary),
        "cancel" => PointerChange::Cancel,
        _ => return Err("unknown pointer phase".into()),
    };
    let samples = if let Some(batch) = node.children() {
        if !rest.is_empty() || change != PointerChange::Move || batch.nodes().is_empty() {
            return Err("expected a nonempty move batch".into());
        }
        let mut samples = Vec::new();
        let mut previous = Duration::ZERO;
        for child in batch.nodes() {
            let [time, entries @ ..] = child.entries() else {
                return Err("expected sample offset".into());
            };
            if child.name().value() != "sample"
                || typed(child)
                || child.children().is_some()
                || time.name().is_some()
            {
                return Err("invalid pointer sample".into());
            }
            let offset = Duration::from_millis(unsigned(time)?);
            if offset < previous {
                return Err("sample offsets must be chronological".into());
            }
            samples.push(sample(&device, offset, entries)?);
            previous = offset;
        }
        samples
    } else {
        vec![sample(&device, Duration::ZERO, rest)?]
    };
    Ok(Step::Pointer {
        id,
        change,
        samples,
    })
}
