//! Native event loop and worker-backed presentation for a portable Syna window.
mod fonts;
pub use fonts::extend_system_fonts;
mod input;
pub mod keyboard;
mod renderer;
#[cfg(target_os = "macos")]
mod voice_over;

use {
    core::time::Duration,
    renderer::Renderer,
    std::sync::Arc,
    syna_a11y_accesskit::{Adapter, Bridge, Response},
    syna_core::Size,
    syna_host::{Application, Event, Viewport, Window, WindowAction},
    winit::{
        application::ApplicationHandler,
        dpi::{LogicalPosition, LogicalSize},
        event::WindowEvent,
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
        window::{Window as Native, WindowId},
    },
};

pub struct Options {
    pub title: String,
    pub size: Size,
    pub minimum: Size,
    #[cfg(feature = "live-inspector")]
    pub open_inspector: bool,
    #[cfg(feature = "live-inspector")]
    pub inspector_fonts: Option<fn() -> syna_text::Text>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: "Syna".into(),
            size: Size {
                width: 800.,
                height: 600.,
            },
            minimum: Size {
                width: 320.,
                height: 200.,
            },
            #[cfg(feature = "live-inspector")]
            open_inspector: false,
            #[cfg(feature = "live-inspector")]
            inspector_fonts: None,
        }
    }
}

#[derive(Default)]
pub struct SystemClipboard(Option<arboard::Clipboard>);

impl SystemClipboard {
    fn get(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.0.is_none() {
            self.0 = arboard::Clipboard::new().ok();
        }
        self.0.as_mut()
    }
}

impl syna_edit::Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        self.get()?.get_text().ok()
    }

    fn write(&mut self, text: &str) -> bool {
        self.get()
            .is_some_and(|clipboard| clipboard.set_text(text).is_ok())
    }
}

enum Wake {
    #[cfg(feature = "mcp")]
    Mcp(Option<syna_mcp::Request>),
    Messages,
    Credit,
    Show,
    Presented(u64, bool),
    Retry,
    Stopped,
    Access(syna_a11y_accesskit::Event),
    #[cfg(target_os = "macos")]
    VoiceOverChanged,
    #[cfg(feature = "live-inspector")]
    Damage(syna_inspect::Damage),
    #[cfg(feature = "live-inspector")]
    CloseInspector(WindowId),
}

impl From<syna_a11y_accesskit::Event> for Wake {
    fn from(event: syna_a11y_accesskit::Event) -> Self {
        Self::Access(event)
    }
}

struct Surface {
    #[cfg(target_os = "macos")]
    _voice_over: voice_over::Subscription,
    adapter: Adapter,
    bridge: Bridge,
    native: Arc<Native>,
    input: input::Input,
    ime: bool,
    retry: Option<Duration>,
    shown: bool,
    #[cfg(feature = "live-inspector")]
    inspector: Option<(syna_live_inspector::Inspector, syna_inspect::History)>,
}

struct Runner<A: Application> {
    window: Window<A>,
    options: Options,
    proxy: EventLoopProxy<Wake>,
    surface: Option<Surface>,
    renderer: Option<Renderer>,
    clipboard: SystemClipboard,
    error: Option<String>,
    #[cfg(feature = "mcp")]
    mcp: Option<syna_mcp::Live>,
}

pub fn run<A: Application>(app: A, options: Options) -> Result<(), String> {
    run_inner(
        app,
        options,
        #[cfg(feature = "mcp")]
        None,
    )
}

/// Expose only this window to an explicitly selected MCP transport.
#[cfg(feature = "mcp")]
pub fn run_with_mcp<A: Application>(
    app: A,
    options: Options,
    endpoint: syna_mcp::Endpoint,
) -> Result<(), String> {
    run_inner(app, options, Some(endpoint))
}

fn run_inner<A: Application>(
    app: A,
    options: Options,
    #[cfg(feature = "mcp")] endpoint: Option<syna_mcp::Endpoint>,
) -> Result<(), String> {
    let events = EventLoop::<Wake>::with_user_event()
        .build()
        .map_err(|error| error.to_string())?;
    let proxy = events.create_proxy();
    let messages = proxy.clone();
    let window = Window::new(app, move || {
        let _ = messages.send_event(Wake::Messages);
    });
    #[cfg(feature = "mcp")]
    let _server = endpoint
        .map(|endpoint| {
            let wake = proxy.clone();
            syna_mcp::Server::start(endpoint, move |request| {
                let _ = wake.send_event(Wake::Mcp(request));
            })
        })
        .transpose()?;
    let mut runner = Runner {
        #[cfg(feature = "mcp")]
        mcp: _server.as_ref().map(|_| syna_mcp::Live::default()),
        window,
        options,
        proxy,
        surface: None,
        renderer: None,
        clipboard: SystemClipboard::default(),
        error: None,
    };
    events
        .run_app(&mut runner)
        .map_err(|error| error.to_string())?;
    runner.error.map_or(Ok(()), Err)
}

impl<A: Application> Runner<A> {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        let logical = |size: Size| LogicalSize::new(size.width, size.height);
        let attributes = Native::default_attributes()
            .with_title(&self.options.title)
            .with_decorations(!self.window.app.client_decorations())
            .with_visible(false)
            .with_inner_size(logical(self.options.size))
            .with_min_inner_size(logical(self.options.minimum));
        let native = Arc::new(
            events
                .create_window(attributes)
                .map_err(|error| error.to_string())?,
        );
        let adapter = Adapter::attach(
            events,
            &native,
            self.proxy.clone(),
            &mut self.window.app.ui_mut().system_accessibility,
        );
        self.renderer = Some(Renderer::new(
            native.clone(),
            self.proxy.clone(),
            self.window.app.presentation().cloned(),
        )?);
        self.surface = Some(Surface {
            #[cfg(target_os = "macos")]
            _voice_over: {
                let proxy = self.proxy.clone();
                voice_over::Subscription::new(move || {
                    let _ = proxy.send_event(Wake::VoiceOverChanged);
                })
            },
            adapter,
            native,
            bridge: Bridge::default(),
            input: input::Input::default(),
            ime: false,
            retry: None,
            shown: false,
            #[cfg(feature = "live-inspector")]
            inspector: None,
        });
        #[cfg(feature = "live-inspector")]
        if self.options.open_inspector
            && let Some(fonts) = self.options.inspector_fonts
        {
            self.open_inspector(events, fonts)?;
        }
        self.resize();
        self.draw(true)
    }

    #[cfg(feature = "live-inspector")]
    fn open_inspector(
        &mut self,
        _events: &ActiveEventLoop,
        fonts: fn() -> syna_text::Text,
    ) -> Result<(), String> {
        let surface = self.surface.as_mut().unwrap();
        let inspector = syna_live_inspector::Inspector::open(_events, fonts())?;
        inspector.refresh();
        surface.inspector = Some((inspector, syna_inspect::History::new(120)));
        self.renderer
            .as_ref()
            .unwrap()
            .inspecting
            .store(true, core::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn emit(&mut self, event: Event) {
        let now = self.renderer.as_ref().unwrap().worker.elapsed();
        self.window.event(event, now, &mut self.clipboard);
    }

    fn resize(&mut self) {
        let native = &self.surface.as_ref().unwrap().native;
        let scale = native.scale_factor();
        self.window.requests.maximized = native.is_maximized();
        let physical = native.inner_size();
        let logical = physical.to_logical::<f32>(scale);
        self.renderer
            .as_ref()
            .unwrap()
            .resize(physical.into(), scale as f32);
        self.emit(Event::Viewport(Viewport {
            size: Size {
                width: logical.width,
                height: logical.height,
            },
            scale,
        }));
        self.renderer
            .as_mut()
            .unwrap()
            .worker
            .set_occluded(!self.window.visible());
    }

    fn draw(&mut self, redraw: bool) -> Result<(), String> {
        if !self.window.visible() || self.window.closing() {
            return Ok(());
        }
        let surface = self.surface.as_mut().unwrap();
        let renderer = self.renderer.as_mut().unwrap();
        #[cfg(feature = "live-inspector")]
        if let Some((_, history)) = &mut surface.inspector {
            let ui = self.window.app.ui_mut();
            history.diagnostics.begin(&ui.world, &mut ui.layout);
        }
        let frame = self
            .window
            .frame(renderer.worker.elapsed(), &mut self.clipboard);
        #[cfg(feature = "live-inspector")]
        if let Some((inspector, history)) = &mut surface.inspector {
            let (action, subject) = self.window.app.inspection();
            history.action = action;
            let (ui, extractor) = self.window.app.resources();
            history.capture_frame(
                &ui.world,
                subject,
                &ui.layout,
                &frame.stats,
                extractor,
                frame.transaction.as_ref(),
            );
            inspector.refresh();
        }
        surface.adapter.update_if_active(|| {
            self.window.app.semantics(&mut surface.bridge.window);
            surface.bridge.update(surface.native.scale_factor())
        });
        renderer.submit(&mut self.window, frame, redraw)
    }

    fn stop(&mut self) {
        if let Some(renderer) = self.renderer.take() {
            self.window.event(
                Event::Closing,
                renderer.worker.elapsed(),
                &mut self.clipboard,
            );
            let proxy = self.proxy.clone();
            // The GPU may need the main event loop while tearing down its surface.
            std::thread::spawn(move || {
                drop(renderer);
                let _ = proxy.send_event(Wake::Stopped);
            });
        }
    }

    fn wake(&mut self, wake: Wake) -> Result<(), String> {
        let Some(renderer) = self.renderer.as_mut() else {
            return Ok(());
        };
        let surface = self.surface.as_mut().unwrap();
        let now = renderer.worker.elapsed();
        match wake {
            // Drain once before sleeping so a self-post cannot starve the frame.
            #[cfg(feature = "mcp")]
            Wake::Mcp(None) => self.stop(),
            #[cfg(feature = "mcp")]
            Wake::Mcp(Some(request)) => {
                if !self.window.visible() || self.window.closing() {
                    request.reject("window unavailable");
                    return Ok(());
                }
                let logical = surface
                    .native
                    .inner_size()
                    .to_logical::<f32>(surface.native.scale_factor());
                let size = Size {
                    width: logical.width,
                    height: logical.height,
                };
                self.mcp.as_mut().unwrap().handle(
                    request,
                    &mut self.window,
                    &mut self.clipboard,
                    size,
                    now,
                );
                if self.window.pending() {
                    self.window.dispatch(now, &mut self.clipboard);
                }
                if self.window.due(now) {
                    return self.draw(false);
                }
            }
            Wake::Messages => {}
            Wake::Credit => {
                renderer.poll(&mut self.window)?;
                if self.window.recovering() && renderer.worker.queued() == 0 {
                    return self.draw(false);
                }
            }
            Wake::Show => {
                surface.shown = true;
                surface.native.set_visible(true);
                surface.native.request_redraw();
            }
            Wake::Presented(epoch, geometry) => {
                if geometry {
                    if let Some(presentation) = self.window.app.presentation() {
                        presentation.acknowledge();
                    }
                    surface.adapter.update_if_active(|| {
                        self.window.app.semantics(&mut surface.bridge.window);
                        surface.bridge.update(surface.native.scale_factor())
                    });
                    #[cfg(feature = "live-inspector")]
                    if let Some((inspector, _)) = &surface.inspector {
                        inspector.refresh();
                    }
                }
                surface.retry = None;
                self.emit(Event::Presented(epoch));
            }
            Wake::Retry => {
                surface
                    .retry
                    .get_or_insert(now + Duration::from_millis(100));
            }
            #[cfg(target_os = "macos")]
            Wake::VoiceOverChanged => {
                let ui = self.window.app.ui_mut();
                let previous = ui.accessibility_preferences();
                ui.system_accessibility = syna_a11y_accesskit::system_preferences();
                if previous != ui.accessibility_preferences() {
                    surface.native.request_redraw();
                }
            }
            Wake::Access(event) => {
                match surface
                    .adapter
                    .event(event, &mut surface.bridge, &self.window.app.ui().world)
                {
                    Response::Ignore => return Ok(()),
                    Response::Refresh => {}
                    Response::Request(request) => self.emit(Event::Access(request)),
                }
                return self.draw(false);
            }
            #[cfg(feature = "live-inspector")]
            Wake::Damage(damage) => {
                if let Some((inspector, history)) = &mut surface.inspector {
                    history.rendered(damage);
                    if !damage.redraw {
                        inspector.refresh();
                    }
                }
            }
            #[cfg(feature = "live-inspector")]
            Wake::CloseInspector(id) => {
                if surface
                    .inspector
                    .as_ref()
                    .is_some_and(|(inspector, _)| inspector.id() == id)
                {
                    renderer
                        .inspecting
                        .store(false, core::sync::atomic::Ordering::Relaxed);
                    surface.inspector = None;
                    self.window.app.ui_mut().layout.stop_trace();
                    if !surface.adapter.active() {
                        surface.bridge.clear();
                    }
                    surface.native.focus_window();
                    surface.native.request_redraw();
                }
            }
            Wake::Stopped => {}
        }
        Ok(())
    }

    fn native_event(
        &mut self,
        _events: &ActiveEventLoop,
        id: WindowId,
        event: WindowEvent,
    ) -> Result<(), String> {
        if self.renderer.is_none() {
            return Ok(());
        }
        let surface = self.surface.as_mut().unwrap();
        #[cfg(feature = "live-inspector")]
        if let Some((inspector, history)) = &mut surface.inspector
            && inspector.id() == id
        {
            if matches!(event, WindowEvent::RedrawRequested) {
                inspector.update_accessibility(surface.native.has_focus(), || {
                    if !surface.adapter.active() {
                        self.window.app.semantics(&mut surface.bridge.window);
                        surface.bridge.update(surface.native.scale_factor());
                    }
                    surface.bridge.snapshot()
                });
            }
            let ui = self.window.app.ui();
            if !inspector.event(event, &ui.world, &ui.layout, history)? {
                let _ = self.proxy.send_event(Wake::CloseInspector(id));
            }
            return Ok(());
        }
        if surface.native.id() != id {
            return Ok(());
        }
        surface.adapter.process_event(
            &surface.native,
            &event,
            &mut self.window.app.ui_mut().system_accessibility,
        );
        match event {
            WindowEvent::CloseRequested => self.emit(Event::CloseRequested),
            WindowEvent::Destroyed => self.stop(),
            WindowEvent::Occluded(hidden) if surface.shown => {
                self.emit(Event::Occluded(hidden));
                self.resize();
                return self.draw(true);
            }
            WindowEvent::RedrawRequested
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. } => {
                self.resize();
                return self.draw(true);
            }
            _ => {
                if let Some(input) = surface
                    .input
                    .translate(event, surface.native.scale_factor())
                {
                    #[cfg(feature = "live-inspector")]
                    if matches!(
                        input,
                        Event::Key {
                            key: syna_host::Key::Named(syna_host::NamedKey::F12),
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    ) && let Some(fonts) = self.options.inspector_fonts
                    {
                        if let Some((inspector, _)) = &surface.inspector {
                            let _ = self.proxy.send_event(Wake::CloseInspector(inspector.id()));
                        } else {
                            self.open_inspector(_events, fonts)?;
                            return self.draw(false);
                        }
                        return Ok(());
                    }
                    if self.window.app.client_decorations()
                        && let Event::Pointer {
                            position, change, ..
                        } = &input
                        && !surface.native.is_maximized()
                    {
                        use {
                            syna_input::{Button, PointerChange},
                            winit::window::CursorIcon,
                        };
                        let size = surface
                            .native
                            .inner_size()
                            .to_logical::<f32>(surface.native.scale_factor());
                        let edge = input::resize_edge(*position, [size.width, size.height]);
                        if *change == PointerChange::Move {
                            surface
                                .native
                                .set_cursor(edge.map(CursorIcon::from).unwrap_or_default());
                        }
                        if *change == PointerChange::Down(Button::Primary)
                            && let Some(direction) = edge
                            && surface.native.drag_resize_window(direction).is_ok()
                        {
                            return Ok(());
                        }
                    }
                    if matches!(input, Event::Focus(false)) {
                        self.emit(Event::CancelIme);
                    }
                    self.emit(input);
                    self.apply_window_action();
                }
            }
        }
        Ok(())
    }

    fn apply_window_action(&mut self) {
        let Some(action) = self.window.requests.window_action.take() else {
            return;
        };
        let native = &self.surface.as_ref().unwrap().native;
        match action {
            WindowAction::Drag => {
                let _ = native.drag_window();
            }
            WindowAction::Present => {
                native.set_minimized(false);
                native.focus_window();
                #[cfg(target_os = "linux")]
                {
                    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
                    if native
                        .window_handle()
                        .is_ok_and(|handle| matches!(handle.as_raw(), RawWindowHandle::Wayland(_)))
                    {
                        native.request_user_attention(Some(
                            winit::window::UserAttentionType::Informational,
                        ));
                    }
                }
                native.request_redraw();
            }
            WindowAction::Minimize => native.set_minimized(true),
            WindowAction::ToggleMaximize => native.set_maximized(!native.is_maximized()),
        }
    }

    fn wait(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        events.set_control_flow(ControlFlow::Wait);
        let Some(renderer) = self.renderer.as_mut() else {
            return Ok(());
        };
        let now = renderer.worker.elapsed();
        if self.window.pending() && !self.window.closing() {
            self.window.dispatch(now, &mut self.clipboard);
        }
        if self.window.visible() {
            renderer.settle_resize(now);
            let retry = &mut self.surface.as_mut().unwrap().retry;
            if retry.is_some_and(|deadline| deadline <= now) {
                *retry = None;
                self.draw(true)?;
            } else if self.window.due(now) {
                self.draw(false)?;
            }
        }
        if self.window.closing() {
            self.stop();
            return Ok(());
        }
        self.apply_window_action();
        if let Some(size) = self.window.requests.size.take() {
            let native = &self.surface.as_ref().unwrap().native;
            // Wayland can apply the request synchronously without a Resized event.
            // Read back the actual size since the compositor may constrain it.
            if native
                .request_inner_size(LogicalSize::new(size.width, size.height))
                .is_some()
            {
                self.resize();
            }
        }
        if let Some(title) = self.window.requests.title.take() {
            self.surface.as_ref().unwrap().native.set_title(&title);
        }
        if let Some(area) = self.window.requests.ime.take() {
            let surface = self.surface.as_mut().unwrap();
            if surface.ime != area.is_some() {
                surface.ime = area.is_some();
                #[cfg(target_os = "macos")]
                if !surface.ime {
                    input::discard_marked_text(&surface.native);
                }
                surface.native.set_ime_allowed(surface.ime);
            }
            if let Some(rect) = area {
                surface.native.set_ime_cursor_area(
                    LogicalPosition::new(rect.x, rect.y),
                    LogicalSize::new(rect.size.width, rect.size.height),
                );
            }
        }
        if let Some(dialog) = self.window.requests.file_dialog.take() {
            #[cfg(feature = "file-dialogs")]
            let result = pick_file(&dialog, &self.surface.as_ref().unwrap().native);
            #[cfg(not(feature = "file-dialogs"))]
            let result = Err("Native file dialogs are disabled".into());
            self.emit(Event::FileChosen(dialog, result));
            events.set_control_flow(ControlFlow::Poll);
            return Ok(());
        }
        if self.window.visible() {
            let now = self.renderer.as_ref().unwrap().worker.elapsed();
            let surface = self.surface.as_ref().unwrap();
            if self.window.due(now) {
                surface.native.request_redraw();
            } else if let Some(deadline) = self
                .window
                .deadline()
                .into_iter()
                .chain(surface.retry)
                .chain(self.renderer.as_ref().unwrap().resize_deadline())
                .min()
            {
                events.set_control_flow(ControlFlow::wait_duration(deadline.saturating_sub(now)));
            }
        }
        Ok(())
    }

    fn check(&mut self, events: &ActiveEventLoop, result: Result<(), String>) {
        if let Err(error) = result {
            self.error = Some(error);
            if self.renderer.is_some() {
                self.stop()
            } else {
                events.exit()
            }
        }
    }
}

impl<A: Application> ApplicationHandler<Wake> for Runner<A> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.surface.is_none() {
            let result = self.open(events);
            self.check(events, result);
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, wake: Wake) {
        if matches!(wake, Wake::Stopped) {
            events.exit();
            return;
        }
        let result = self.wake(wake);
        self.check(events, result);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let result = self.native_event(events, id, event);
        self.check(events, result);
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let result = self.wait(events);
        self.check(events, result);
    }
}

#[cfg(feature = "file-dialogs")]
fn pick_file(dialog: &syna_host::FileDialog, parent: &Native) -> Result<Option<String>, String> {
    use syna_host::FileDialog;
    let (FileDialog::Open { extension } | FileDialog::Save { extension, .. }) = dialog;
    let picker = rfd::FileDialog::new().set_parent(parent);
    let picker = if extension.is_empty() {
        picker
    } else {
        picker.add_filter(extension.to_uppercase(), &[extension])
    };
    let path = match dialog {
        FileDialog::Open { .. } => picker.pick_file(),
        FileDialog::Save { suggested, .. } => picker.set_file_name(suggested).save_file(),
    };
    path.map(|path| {
        path.into_os_string()
            .into_string()
            .map_err(|_| String::from("Path is not valid UTF-8"))
    })
    .transpose()
}
