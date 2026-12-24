use {
    super::{Command, RenderJob, Request, Surface},
    core::time::Duration,
    syna_a11y::Window,
    syna_core::Size,
    syna_edit::Clipboard,
    syna_host::Application,
    syna_host_headless::{Event, Step, Target, dispatch_input},
};

/// Keep provider identities distinct from the native screen reader's update stream.
#[derive(Default)]
pub struct Live {
    semantics: Window,
}

impl Live {
    pub fn handle<A: Application>(
        &mut self,
        request: Request,
        window: &mut syna_host::Window<A>,
        clipboard: &mut dyn Clipboard,
        size: Size,
        now: Duration,
    ) {
        if matches!(request.command, Command::Tree(_) | Command::Action(..)) {
            window.app.semantics(&mut self.semantics);
        }
        request.handle(&mut Native {
            window,
            clipboard,
            size,
            now,
            semantics: &self.semantics,
        });
    }
}

struct Native<'a, A: Application> {
    window: &'a mut syna_host::Window<A>,
    clipboard: &'a mut dyn Clipboard,
    size: Size,
    now: Duration,
    semantics: &'a Window,
}

impl<A: Application> Surface for Native<'_, A> {
    fn size(&self) -> Size {
        self.size
    }

    fn semantics(&self) -> &Window {
        self.semantics
    }

    fn screenshot(&mut self) -> Result<RenderJob, String> {
        let width = self.size.width.round() as u32;
        let height = self.size.height.round() as u32;
        if width == 0
            || height == 0
            || width > 16384
            || height > 16384
            || width * height > 16_777_216
        {
            return Err("invalid or oversized viewport".into());
        }
        // Snapshot on the UI thread, sample and rasterize on the MCP worker.
        let scene = self.window.app.extractor().scene().clone();
        let now = self.now;
        Ok(Box::new(move || {
            let sample = scene.sample(now);
            let scene = sample.as_ref().map_or(&scene, |(scene, _)| scene);
            syna_render::cpu_frame_scaled(scene, width as u16, height as u16, 1.)
                .into_png()
                .map_err(|error| error.to_string())
        }))
    }

    fn input(&mut self, step: Step) -> Result<(), String> {
        let event = match &step {
            Step::Key(key) => Event::Key(key),
            Step::Text(text) => Event::Text(text),
            Step::Tap(position) => Event::Tap(*position),
            Step::Scroll(delta) => Event::Scroll(*delta),
            Step::Action(Target::Id(id), action) => {
                let request = self
                    .semantics
                    .request(&self.window.app.ui().world, *id, *action, None)
                    .ok_or("missing, stale, disabled or unsupported target")?;
                Event::Semantic(request)
            }
            _ => return Err("unsupported input".into()),
        };
        dispatch_input(event, |event| {
            self.window.event(event, self.now, self.clipboard)
        })
    }
}
