//! Restrict local MCP objects to the account running the application.
use {
    std::{ffi::CString, io, ptr::null_mut},
    windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorA,
            SECURITY_ATTRIBUTES,
        },
        System::Threading::GetCurrentProcess,
    },
};

pub(super) fn with_user_access<T>(
    create: impl FnOnce(&mut SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    // SAFETY: the current process pseudo-handle is always valid.
    let sid = super::windows_local::user_sid(unsafe { GetCurrentProcess() })?;
    let sddl = CString::new(format!("D:P(A;;GA;;;{sid})"))?;
    let mut attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    // SAFETY: SDDL is NUL terminated. The descriptor lives through synchronous
    // object creation and is freed using the allocator required by Win32.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorA(
            sddl.as_ptr().cast(),
            1,
            &mut attrs.lpSecurityDescriptor,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let result = create(&mut attrs);
        LocalFree(attrs.lpSecurityDescriptor);
        result
    }
}
