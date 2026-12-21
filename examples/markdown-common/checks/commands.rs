//! Comparison-only recording. Real documents and interactive input are never logged.
use {
    super::*,
    syna::headless::{Runner, Step},
};

pub fn compare(directory: &std::path::Path) -> Result<(), String> {
    let steps = syna::headless::parse(markdown_common::COMPARISON)?;
    syna::headless::verify(Reader::headless, &steps, Some(directory))?;
    let mut hosted = Reader::headless();
    hosted.window.app.trace = Some(Vec::new());
    let mut runner = Runner::new(hosted);
    let mut lines = vec![];
    let mut previous = 0;
    for (index, step) in steps.iter().enumerate() {
        runner.step(step)?;
        let reader = &runner.app().window.app;
        let commands = reader.trace.as_ref().unwrap();
        for command in &commands[previous..] {
            lines.push(format!("{} {command}", index + 1));
        }
        previous = commands.len();
        if let Step::Screenshot(file) = step {
            let view = &reader.view;
            let (anchor, focus) = view.selection();
            let key = view
                .list()
                .key_at([1., 0.])
                .ok_or("missing scroll anchor")?;
            let first = view
                .document()
                .blocks
                .iter()
                .enumerate()
                .find(|(index, _)| view.key(*index) == key)
                .ok_or("stale anchor")?
                .1;
            let top = view.list().row_top(key).unwrap();
            let reference = markdown_common::checkpoint(file).ok_or("missing checkpoint")?;
            if view.source() != reference.source
                || (anchor.byte, focus.byte) != reference.selection
                || first.source.start != reference.first_block
            {
                return Err(format!("Document state diverged at {file}"));
            }
            lines.push(format!(
                "{file} source={:?} selection={anchor:?}..{focus:?} anchor={} top={top} offset={}",
                view.source().to_string(),
                first.source.start,
                view.offset()
            ));
        }
    }
    if previous == 0 {
        return Err("no commands recorded".into());
    }
    std::fs::write(directory.join("commands.txt"), lines.join("\n"))
        .map_err(|error| error.to_string())?;
    println!("Verified {} steps and {previous} commands", steps.len());
    Ok(())
}
