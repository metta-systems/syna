use {
    crate::cpu,
    core::{cell::RefCell, ffi::c_void},
    std::collections::BTreeMap,
    syna_wgpu::Gpu,
};

struct Renderer {
    #[cfg(debug_assertions)]
    first_frame: bool,
    gpu: Gpu,
    size: (u32, u32),
}

thread_local! {
    static RENDERERS: RefCell<BTreeMap<i64, Renderer>> = const { RefCell::new(BTreeMap::new()) };
}

pub(super) fn close(id: i64) {
    RENDERERS.with_borrow_mut(|renderers| renderers.remove(&id));
}

impl Renderer {
    fn resize(&mut self, width: u32, height: u32) {
        if self.size != (width, height) {
            self.gpu.resize(width, height);
            self.gpu.size_surface(width, height);
            self.size = (width, height);
        }
    }
}

/// # Safety
/// UIKit must keep the same layer alive on this thread until close or fallback.
#[unsafe(no_mangle)]
unsafe extern "C" fn syna_ios_metal_tick(
    id: i64,
    width: i32,
    height: i32,
    scale: f32,
    layer: *mut c_void,
) -> i32 {
    const FALLBACK: i32 = -2;
    let mut failure = None;
    let status = cpu::tick_with(id, width, height, scale, |scene| {
        let size = (width as u32, height as u32);
        let result = RENDERERS.with_borrow_mut(|renderers| -> Result<bool, String> {
            use std::collections::btree_map::Entry;
            let renderer = match renderers.entry(id) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    // SAFETY: the view releases this renderer before detaching its layer.
                    let gpu = unsafe { Gpu::metal_layer(layer, size.0, size.1) }?;
                    entry.insert(Renderer {
                        #[cfg(debug_assertions)]
                        first_frame: true,
                        gpu,
                        size,
                    })
                }
            };
            renderer.resize(size.0, size.1);
            renderer.gpu.draw_scaled(scene, None, scale)?;
            let presented = renderer.gpu.last_draw_presented();
            #[cfg(debug_assertions)]
            if presented && renderer.first_frame {
                eprintln!("Syna Metal presented {width}x{height} at {scale}x");
                renderer.first_frame = false;
            }
            Ok(presented)
        });
        match result {
            Ok(presented) => presented,
            Err(error) => {
                failure = Some(error);
                false
            }
        }
    });
    if let Some(error) = failure {
        close(id);
        eprintln!("Syna falling back to CPU rendering: {error}");
        return FALLBACK;
    }
    status as i32
}
