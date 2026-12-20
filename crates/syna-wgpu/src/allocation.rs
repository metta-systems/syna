use super::Gpu;
use core::time::Duration;

const STEP: u32 = 128;
const BASE_STEPS: u32 = 2;
const MAX_STEPS: u32 = 8;
// Image, scratch, Vello target and two Metal drawables at four bytes per pixel.
const MAX_EXTRA_PIXELS: u64 = 20 * 1024 * 1024 / (5 * 4);
const LOOKAHEAD: Duration = Duration::from_millis(750);
const QUIET: Duration = Duration::from_millis(250);

// Project each axis separately. Cold and slow resizes keep the base reserve.
fn reserve(delta: u32, interval: Option<Duration>) -> u32 {
    let Some(elapsed) = interval.filter(|elapsed| !elapsed.is_zero()) else {
        return BASE_STEPS;
    };
    let distance = f64::from(delta) * LOOKAHEAD.div_duration_f64(elapsed);
    ((distance / f64::from(STEP)) as u32).clamp(BASE_STEPS, MAX_STEPS)
}

/// Physical backing size for a window. Layout and input always use the viewport.
#[derive(Clone, Copy)]
pub struct WindowAllocation {
    viewport: (u32, u32),
    extent: (u32, u32),
    limit: Option<u32>,
    last_resize: Option<Duration>,
    smallest_area: u64,
}

impl Gpu {
    /// Opt in before handing the window GPU to the worker. Other backends
    /// retain exact sizing until they can crop without scaling the content.
    pub fn window_allocation(&self) -> WindowAllocation {
        let extent = (self.image.width(), self.image.height());
        #[cfg(target_os = "macos")]
        let limit = self.surface.as_ref().and_then(|surface| {
            // SAFETY: Borrow the live layer under wgpu's lock during setup.
            // No GPU resources are released or changed through the HAL.
            unsafe {
                let metal = surface.surface.as_hal::<vello::wgpu::hal::api::Metal>()?;
                metal
                    .render_layer()
                    .lock()
                    .setContentsGravity(objc2_quartz_core::kCAGravityTopLeft);
            }
            Some(
                self.context.devices[0]
                    .device
                    .limits()
                    .max_texture_dimension_2d,
            )
        });
        #[cfg(not(target_os = "macos"))]
        let limit = None;
        WindowAllocation {
            viewport: extent,
            extent,
            limit,
            last_resize: None,
            smallest_area: 0,
        }
    }
}

impl WindowAllocation {
    pub fn extent(&self) -> (u32, u32) {
        self.extent
    }

    pub fn resize(&mut self, size: (u32, u32), now: Duration) {
        if size == self.viewport || size.0 == 0 || size.1 == 0 {
            return;
        }
        let interval = self
            .last_resize
            .replace(now)
            .and_then(|last| now.checked_sub(last))
            .filter(|elapsed| *elapsed < QUIET);
        let previous = core::mem::replace(&mut self.viewport, size);
        self.extent = self.limit.map_or(size, |limit| {
            let area = |(width, height)| u64::from(width) * u64::from(height);
            // Leave room to reverse the drag without crossing the slack limit.
            let smallest = if interval.is_some() {
                self.smallest_area
            } else {
                area(previous)
            };
            self.smallest_area = smallest.min(area(size));
            let horizontal = reserve(size.0.saturating_sub(previous.0), interval);
            let vertical = reserve(size.1.saturating_sub(previous.1), interval);
            for extra in (0..=horizontal.max(vertical)).rev() {
                let grow = |current: u32, needed: u32, steps: u32| {
                    if needed <= current {
                        return current;
                    }
                    needed
                        .checked_next_multiple_of(STEP)
                        .unwrap_or(needed)
                        .saturating_add(extra.min(steps) * STEP)
                        .min(limit)
                        .max(needed)
                };
                let candidate = (
                    grow(self.extent.0, size.0, horizontal),
                    grow(self.extent.1, size.1, vertical),
                );
                let base = if extra > BASE_STEPS {
                    self.smallest_area
                } else {
                    area(size)
                };
                if area(candidate) - base <= MAX_EXTRA_PIXELS {
                    return candidate;
                }
            }
            size
        });
    }

    pub fn deadline(&self) -> Option<Duration> {
        self.last_resize
            .filter(|_| self.extent != self.viewport)
            .map(|last| last.saturating_add(QUIET))
    }

    /// Request a redraw when this returns true, even for an idle scene.
    pub fn settle(&mut self, now: Duration) -> bool {
        if self.deadline().is_some_and(|deadline| now >= deadline) {
            self.extent = self.viewport;
            self.last_resize = None;
            return true;
        }
        false
    }

    /// Apply on the render thread before drawing the next scene.
    pub fn apply(&self, gpu: &mut Gpu) {
        let (width, height) = self.extent;
        if (gpu.image.width(), gpu.image.height()) != self.extent {
            gpu.resize(width, height);
        }
        gpu.size_surface(width, height);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> WindowAllocation {
        WindowAllocation {
            viewport: (500, 300),
            extent: (500, 300),
            limit: Some(4096),
            last_resize: None,
            smallest_area: 0,
        }
    }

    #[test]
    fn only_real_viewport_changes_postpone_reclamation() {
        let mut allocation = window();
        allocation.resize((513, 299), Duration::ZERO);
        assert_eq!(allocation.extent(), (896, 300));
        allocation.resize((600, 289), QUIET);
        assert_eq!(allocation.extent(), (896, 300));
        allocation.resize((600, 289), QUIET * 2);
        allocation.resize((0, 0), QUIET * 2);
        assert!(!allocation.settle(QUIET * 2 - Duration::from_nanos(1)));
        assert!(allocation.settle(QUIET * 2));
        assert_eq!(allocation.extent(), (600, 289));
        assert_eq!(allocation.deadline(), None);
        assert!(!allocation.settle(QUIET * 3));
    }

    #[test]
    fn growth_reserves_only_the_steps_that_fit() {
        for (height, expected_width) in [(720, 896), (4096, 768), (8192, 640), (16384, 513)] {
            let mut allocation = window();
            allocation.limit = Some(16384);
            allocation.resize((500, height), Duration::ZERO);
            allocation.settle(QUIET);
            allocation.resize((513, height), QUIET);
            assert_eq!(allocation.extent(), (expected_width, height));
        }
    }

    #[test]
    fn fast_growth_is_per_axis_and_expires_even_without_a_timer_wake() {
        for (elapsed, width) in [(0, 896), (8, 1664), (100, 896), (250, 896)] {
            let mut allocation = window();
            allocation.resize((499, 299), Duration::ZERO);
            allocation.resize((513, 301), Duration::from_millis(elapsed));
            assert_eq!(allocation.extent(), (width, 640));
        }
    }

    #[test]
    fn wide_drag_reuses_capacity_on_return() {
        for warm in [false, true] {
            let mut allocation = window();
            allocation.resize((396, 720), Duration::ZERO);
            allocation.settle(QUIET);
            if warm {
                allocation.resize((386, 720), QUIET);
            }
            let mut changes = Vec::new();
            for phase in 0..100 {
                let width = 400 + 22 * phase.min(100 - phase);
                let before = allocation.extent();
                allocation.resize(
                    (width, 720),
                    QUIET + Duration::from_millis((phase as u64 + 1) * 8),
                );
                if before != allocation.extent() {
                    changes.push(allocation.extent());
                }
            }
            if warm {
                assert_eq!(changes, [(1536, 720)]);
            } else {
                assert_eq!(changes, [(768, 720), (1792, 720)]);
            }
            assert!(allocation.settle(Duration::from_secs(2)));
            assert_eq!(allocation.extent(), (422, 720));
        }
    }

    #[test]
    fn cross_axis_growth_and_large_shrinks_release_excess_immediately() {
        let mut allocation = window();
        for size in [(4096, 300), (300, 4096), (300, 100)] {
            allocation.resize(size, Duration::ZERO);
            assert_eq!(allocation.extent(), size);
            assert_eq!(allocation.deadline(), None);
        }
    }

    #[test]
    fn padding_respects_device_limit_and_requires_cropping() {
        let mut allocation = window();
        allocation.limit = Some(1000);
        allocation.resize((999, 999), Duration::ZERO);
        assert_eq!(allocation.extent(), (1000, 1000));
        allocation.resize((1000, 1000), Duration::ZERO);
        assert_eq!(allocation.deadline(), None);
        allocation.limit = None;
        allocation.resize((601, 301), Duration::ZERO);
        assert_eq!(allocation.extent(), (601, 301));
        assert_eq!(allocation.deadline(), None);
    }
}
