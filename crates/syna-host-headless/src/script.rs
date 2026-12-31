mod pointer;
use {
    super::{Action, Capture, Duration, HeadlessApp, Runner, Size, Step, Target},
    kdl::{KdlDocument, KdlEntry, KdlNode},
    std::{fs, path::Path},
};

pub fn parse(source: &str) -> Result<Vec<Step>, String> {
    let document = source
        .parse::<KdlDocument>()
        .map_err(|error| format!("{error:?}"))?;
    if document.nodes().is_empty() {
        return Err("empty script".into());
    }
    document
        .nodes()
        .iter()
        .enumerate()
        .map(|(index, node)| {
            parse_node(node).map_err(|error| {
                format!(
                    "step {} {} at byte {}: {error}",
                    index + 1,
                    node.name().value(),
                    node.span().offset()
                )
            })
        })
        .collect()
}

fn number(entry: &KdlEntry) -> Result<f64, String> {
    let value = entry.value();
    let number = value
        .as_float()
        .or_else(|| value.as_integer().map(|integer| integer as f64))
        .ok_or("expected number")?;
    if !number.is_finite() {
        return Err("expected finite number".into());
    }
    Ok(number)
}

fn string(entry: &KdlEntry) -> Result<String, String> {
    entry
        .value()
        .as_string()
        .map(str::to_owned)
        .ok_or_else(|| "expected string".into())
}

fn target(entry: &KdlEntry) -> Result<Target, String> {
    if let Some(position) = entry.value().as_integer() {
        return usize::try_from(position)
            .ok()
            .filter(|index| *index > 0)
            .map(Target::Item)
            .ok_or_else(|| "expected positive item number".into());
    }
    Ok(Target::Name(string(entry)?))
}

fn parse_node(node: &KdlNode) -> Result<Step, String> {
    let name = node.name().value();
    let args = node.entries();
    if name == "pointer" {
        return pointer::parse(node);
    }
    if node.children().is_some()
        || node.ty().is_some()
        || args.iter().enumerate().any(|(index, entry)| {
            entry.ty().is_some()
                || entry.name().is_some_and(|property| {
                    name != "viewport" || index != 2 || property.value() != "scale"
                })
        })
    {
        return Err("unexpected block, type or property".into());
    }
    Ok(match (name, args) {
        ("viewport", [width, height, ..])
            if args.len() == 2 || (args.len() == 3 && args[2].name().is_some()) =>
        {
            Step::Viewport {
                size: Size {
                    width: number(width)? as f32,
                    height: number(height)? as f32,
                },
                scale: args.get(2).map(number).transpose()?.unwrap_or(1.) as f32,
            }
        }
        ("advance", [time]) => Step::Advance(Duration::from_millis(
            time.value()
                .as_integer()
                .and_then(|value| value.try_into().ok())
                .ok_or("expected nonnegative integer milliseconds")?,
        )),
        ("tap", [x, y]) => Step::Tap([number(x)? as f32, number(y)? as f32]),
        ("magnify", [x, y, factor]) => Step::Magnify {
            position: [number(x)? as f32, number(y)? as f32],
            factor: number(factor)?,
        },
        ("scroll", [amount]) => Step::Scroll(number(amount)?),
        ("key", [key]) => Step::Key(string(key)?),
        ("text", [text]) => Step::Text(string(text)?),
        ("click", [entry]) => Step::Action(target(entry)?, Action::Click),
        ("focus", [entry]) => Step::Action(target(entry)?, Action::Focus),
        ("context-menu", [entry]) => Step::Action(target(entry)?, Action::ShowContextMenu),
        ("expect-focus", [entry]) => Step::ExpectFocus(target(entry)?),
        ("expect-text", [entry]) => Step::ExpectText(string(entry)?),
        ("expect-idle", []) => Step::ExpectIdle,
        ("screenshot", [file]) => Step::Screenshot(string(file)?),
        ("dump-world", [file]) => Step::DumpWorld(string(file)?),
        ("dump-accessibility", [file]) => Step::DumpAccessibility(string(file)?),
        _ => return Err("unknown command or incorrect arguments".into()),
    })
}

fn write_artifact(directory: &Path, step: &Step, capture: Capture) -> Result<(), String> {
    let (name, bytes) = match step {
        Step::Screenshot(name) => (
            name,
            capture
                .image
                .into_png()
                .map_err(|error| error.to_string())?,
        ),
        Step::DumpWorld(name) => (
            name,
            serde_json::to_vec_pretty(&capture.world).map_err(|error| error.to_string())?,
        ),
        Step::DumpAccessibility(name) => (
            name,
            serde_json::to_vec_pretty(&capture.accessibility).map_err(|error| error.to_string())?,
        ),
        _ => return Ok(()),
    };
    if Path::new(name).file_name() != Some(name.as_ref()) {
        return Err("artifact must be a single filename".into());
    }
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let path = directory.join(name);
    if path.is_symlink() {
        return Err(format!("refusing symlink {name}"));
    }
    fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// Run two independent instances in lockstep. Retain only the current checkpoint.
pub fn verify<A: HeadlessApp>(
    mut create: impl FnMut() -> A,
    steps: &[Step],
    output: Option<&Path>,
) -> Result<(), String> {
    if steps.is_empty() {
        return Err("empty script".into());
    }
    let mut reference = Runner::new(create());
    let mut replay = Runner::new(create());
    for (index, step) in steps.iter().enumerate() {
        let mut check = || -> Result<(), String> {
            reference.step(step)?;
            replay.step(step)?;
            let capture = reference.capture()?;
            capture.compare(&replay.capture()?)?;
            if let Some(directory) = output {
                write_artifact(directory, step, capture)?
            }
            Ok(())
        };
        let result = check();
        result.map_err(|error| {
            format!(
                "step {} at {:?} {step:?}: {error}",
                index + 1,
                reference.now()
            )
        })?;
    }
    Ok(())
}

/// Standalone entry point for applications with only a replay CLI.
/// Applications with other options should parse once and call [run_script].
pub fn cli<A: HeadlessApp>(create: impl FnMut() -> A) -> Result<(), String> {
    /// Verify a headless replay and save its captures.
    #[derive(argh::FromArgs)]
    struct Options {
        /// input KDL script
        #[argh(option, long = "headless")]
        script: std::path::PathBuf,
        /// capture directory
        #[argh(positional)]
        output: std::path::PathBuf,
    }
    let options: Options = argh::from_env();
    run_script(create, &options.script, &options.output)
}

/// Execute a parsed script path before creating a host window or event loop.
pub fn run_script<A: HeadlessApp>(
    create: impl FnMut() -> A,
    script: &Path,
    output: &Path,
) -> Result<(), String> {
    let source =
        fs::read_to_string(script).map_err(|error| format!("{}: {error}", script.display()))?;
    let steps = parse(&source)?;
    verify(create, &steps, Some(output))?;
    println!("Verified {} steps across two independent runs", steps.len());
    Ok(())
}
