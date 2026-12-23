//! JNI entry points for dev.syna.host.SynaView. All calls belong to the UI thread.
use jni_sys::{JNIEnv, jboolean, jclass, jobject};
#[doc(hidden)]
pub use syna_host::cpu;

/// Export the application factory from an Android cdylib.
#[macro_export]
macro_rules! export {
    ($factory:expr) => {
        #[unsafe(no_mangle)]
        pub extern "system" fn Java_dev_syna_host_SynaView_create(
            _: *mut core::ffi::c_void,
            _: *mut core::ffi::c_void,
        ) -> i64 {
            $crate::cpu::mount($factory)
        }
    };
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_syna_host_SynaView_close(_: *mut JNIEnv, _: jclass, id: i64) {
    cpu::close(id);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_syna_host_SynaView_active(
    _: *mut JNIEnv,
    _: jclass,
    id: i64,
    active: jboolean,
) {
    cpu::active(id, active != 0);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_syna_host_SynaView_touch(
    _: *mut JNIEnv,
    _: jclass,
    id: i64,
    phase: i32,
    x: f32,
    y: f32,
) {
    cpu::touch(id, phase, x, y);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_syna_host_SynaView_presented(_: *mut JNIEnv, _: jclass, id: i64) {
    cpu::presented(id);
}

/// # Safety
/// Called by the VM with a valid JNI environment and an exclusively borrowed
/// writable direct ByteBuffer owned by the view until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_syna_host_SynaView_tick(
    env: *mut JNIEnv,
    _: jclass,
    id: i64,
    width: i32,
    height: i32,
    scale: f32,
    pixels: jobject,
) -> i32 {
    if pixels.is_null() {
        return cpu::Status::Invalid as i32;
    }
    // SAFETY: JNI keeps the buffer referenced during this native method.
    let (data, length) = unsafe {
        (
            (**env).GetDirectBufferAddress.unwrap()(env, pixels),
            (**env).GetDirectBufferCapacity.unwrap()(env, pixels),
        )
    };
    if data.is_null() || !(1..=4096 * 4096 * 4).contains(&length) {
        return cpu::Status::Invalid as i32;
    }
    // SAFETY: the direct buffer is private to the UI thread, never retained here.
    let bytes = unsafe { core::slice::from_raw_parts_mut(data.cast(), length as usize) };
    cpu::tick(id, width, height, scale, bytes) as i32
}
