//! Comparison-only recording. Real documents and interactive input are never logged.
use {
    super::*,
    syna::headless::{Runner, Step},
};

pub fn compare(directory: &std::path::Path) -> Result<(), String> {
    verify_divider()?;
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

/// Exercise the host pointer route because a script tap cannot hold the divider.
fn verify_divider() -> Result<(), String> {
    use syna::{
        host::{Event, Key, MemoryClipboard, NamedKey, Viewport},
        input::{Button, PointerChange},
    };
    let mut window = Reader::headless().window;
    let mut clipboard = MemoryClipboard::default();
    let mut send = |event| {
        window.event(event, Duration::ZERO, &mut clipboard);
        window.frame(Duration::ZERO, &mut clipboard);
        let reader = &window.app;
        (
            reader.size.width,
            reader.side,
            reader.view.root(),
            reader.ui.input().focus(),
            reader
                .ui
                .layout
                .allocated_slot(reader.view.root())
                .unwrap()
                .size
                .width,
        )
    };
    let toggle = || Event::Key {
        key: Key::Named(NamedKey::F8),
        text: None,
        modifiers: Default::default(),
        pressed: true,
        repeat: false,
    };
    let pointer = |x, change| Event::Pointer {
        id: 0,
        kind: Default::default(),
        position: [x, 100.],
        change,
        modifiers: Default::default(),
    };
    let initial = send(Event::Viewport(Viewport {
        size: Size {
            width: 1000.,
            height: 500.,
        },
        scale: 1.,
    }));
    if send(toggle()).0 != 800. {
        return Err("F8 did not open the pane".into());
    }
    send(pointer(803., PointerChange::Down(Button::Primary)));
    for width in [740., 739., 560., 559., 560., 740.] {
        let (pane, outline, document, focus, content) =
            send(pointer(width + 3., PointerChange::Move));
        let side = if width >= 740. { 224. } else { 0. };
        if pane != width
            || outline != side
            || content != width - side
            || document != initial.2
            || focus != initial.3
        {
            return Err(format!(
                "Divider at {width} yielded pane {pane}, outline {outline}, content {content}, focus {focus:?}"
            ));
        }
    }
    send(pointer(743., PointerChange::Up(Button::Primary)));
    if send(pointer(500., PointerChange::Move)).0 != 740. || send(toggle()) != initial {
        return Err("Divider release or restoration failed".into());
    }
    Ok(())
}

#[test]
fn divider_drag_retains_document_and_focus() {
    verify_divider().unwrap();
}
