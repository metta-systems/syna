//! UIKit entry points for the companion SynaView. All calls belong to the main thread.
#[cfg(target_os = "ios")]
mod metal;

#[doc(hidden)]
pub use syna_host::cpu;

/// Export the application factory from an iOS static library.
#[macro_export]
macro_rules! export {
    ($factory:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn syna_ios_create() -> i64 {
            $crate::cpu::mount($factory)
        }
    };
}

#[unsafe(no_mangle)]
pub extern "C" fn syna_ios_close(id: i64) {
    #[cfg(target_os = "ios")]
    metal::close(id);
    cpu::close(id);
}

#[unsafe(no_mangle)]
pub extern "C" fn syna_ios_active(id: i64, active: bool) {
    cpu::active(id, active);
}

#[unsafe(no_mangle)]
pub extern "C" fn syna_ios_touch(id: i64, phase: i32, x: f32, y: f32) {
    cpu::touch(id, phase, x, y);
}

#[unsafe(no_mangle)]
pub extern "C" fn syna_ios_scroll(id: i64, delta: f32) {
    cpu::scroll(id, [0., delta]);
}

#[unsafe(no_mangle)]
pub extern "C" fn syna_ios_presented(id: i64) {
    cpu::presented(id);
}

/// Render into a tightly packed RGBA8 buffer.
///
/// # Safety
/// The native view must exclusively lend `length` initialized, writable bytes
/// at `pixels` for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syna_ios_tick(
    id: i64,
    width: i32,
    height: i32,
    scale: f32,
    pixels: *mut u8,
    length: usize,
) -> i32 {
    if pixels.is_null() || length > 4096 * 4096 * 4 {
        return cpu::Status::Invalid as i32;
    }
    // SAFETY: the view owns the mutable data and keeps it alive until return.
    let bytes = unsafe { core::slice::from_raw_parts_mut(pixels, length) };
    cpu::tick(id, width, height, scale, bytes) as i32
}
