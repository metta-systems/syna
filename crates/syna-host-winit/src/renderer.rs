#[cfg(feature = "live-inspector")]
use core::sync::atomic::{AtomicBool, Ordering};
use {
    super::{Wake, Window},
    core::time::Duration,
    std::sync::{Arc, Mutex},
    syna_host::Application,
    syna_render::{AnimationCommands, Event, OfferError, Worker},
    syna_wgpu::{Gpu, WindowAllocation},
    winit::{event_loop::EventLoopProxy, window::Window as Native},
};

struct Surface {
    allocation: WindowAllocation,
    scale: f32,
    retry: Option<Duration>,
}

pub(super) struct Renderer {
    pub worker: Worker,
    commands: AnimationCommands,
    surface: Arc<Mutex<Surface>>,
    #[cfg(feature = "live-inspector")]
    pub inspecting: Arc<AtomicBool>,
}

impl Renderer {
    pub fn new(
        window: Arc<Native>,
        proxy: EventLoopProxy<Wake>,
        presentation: Option<syna_host::Presentation>,
    ) -> Result<Self, String> {
        let size = window.inner_size();
        let extent = (size.width.max(1), size.height.max(1));
        let scale = window.scale_factor() as f32;
        let mut gpu = Gpu::window(window, extent.0, extent.1)?;
        let surface = Arc::new(Mutex::new(Surface {
            allocation: gpu.window_allocation(),
            scale,
            retry: None,
        }));
        let geometry = surface.clone();
        #[cfg(feature = "live-inspector")]
        let inspecting = Arc::new(AtomicBool::new(false));
        #[cfg(feature = "live-inspector")]
        let tracing = inspecting.clone();
        let credit = proxy.clone();
        let mut first = true;
        let worker = Worker::spawn_with_retirement(
            2,
            2 * 1024 * 1024,
            move || {
                let _ = credit.send_event(Wake::Credit);
            },
            move |scene, damage, _ops| {
                let (allocation, scale) = {
                    let mut surface = geometry.lock().unwrap();
                    surface.retry = None;
                    (surface.allocation, surface.scale)
                };
                allocation.apply(&mut gpu);
                let retired = gpu.draw_scaled(scene, Some(damage), scale)?;
                #[cfg(feature = "live-inspector")]
                if tracing.load(Ordering::Relaxed) {
                    let _ = proxy.send_event(Wake::Damage(syna_inspect::Damage::new(
                        scene.epoch,
                        _ops.is_empty(),
                        damage,
                    )));
                }
                if first {
                    first = false;
                    let _ = proxy.send_event(Wake::Show);
                } else if gpu.last_draw_presented() {
                    let _ = proxy.send_event(Wake::Presented(
                        scene.epoch,
                        presentation
                            .as_ref()
                            .is_some_and(|watch| watch.publish(scene)),
                    ));
                } else {
                    let _ = proxy.send_event(Wake::Retry);
                }
                Ok(retired)
            },
        );
        Ok(Self {
            worker,
            commands: AnimationCommands::default(),
            surface,
            #[cfg(feature = "live-inspector")]
            inspecting,
        })
    }

    pub fn resize(&self, size: (u32, u32), scale: f32) {
        if size.0 > 0 && size.1 > 0 {
            let mut surface = self.surface.lock().unwrap();
            surface.allocation.resize(size, self.worker.elapsed());
            surface.scale = scale;
        }
    }

    pub fn resize_deadline(&self) -> Option<Duration> {
        let surface = self.surface.lock().unwrap();
        surface.allocation.deadline().or(surface.retry)
    }

    pub fn settle_resize(&mut self, now: Duration) {
        let mut surface = self.surface.lock().unwrap();
        if surface.allocation.settle(now) || surface.retry.is_some_and(|deadline| deadline <= now) {
            // A busy worker can coalesce a redraw. Retry until it takes the new size.
            surface.retry = Some(now + Duration::from_millis(16));
            self.worker.request_redraw();
        }
    }

    pub fn poll<A: Application>(&mut self, window: &mut Window<A>) -> Result<(), String> {
        while let Some(event) = self.worker.poll() {
            match event {
                Event::Retired { through } => window.app.extractor().retire_through(through),
                Event::Applied {
                    epoch,
                    result: Ok(()),
                    ..
                } => self.commands.acknowledge(epoch),
                Event::Applied { result: Err(_), .. } => window.recover(),
                Event::Failed(error) => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn submit<A: Application>(
        &mut self,
        window: &mut Window<A>,
        frame: syna_host::Frame,
        redraw: bool,
    ) -> Result<(), String> {
        if let Some(delta) = &frame.transaction {
            self.commands.record(delta, self.worker.byte_limit())?;
        }
        let transaction = if window.take_recovery(self.worker.queued() == 0) {
            Some(self.commands.snapshot(window.app.extractor().scene()))
        } else if window.recovering() {
            return Ok(());
        } else {
            frame.transaction
        };
        if let Some(transaction) = transaction {
            match self.worker.offer(transaction) {
                Ok(()) => {}
                Err(OfferError::Busy(_)) => window.recover(),
                Err(error) => return Err(error.to_string()),
            }
        } else if redraw {
            self.worker.request_redraw();
        }
        Ok(())
    }
}
