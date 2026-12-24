use std::{ffi::CStr, io, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree},
    Security::{
        Authorization::ConvertSidToStringSidA, GetTokenInformation, SECURITY_MAX_SID_SIZE,
        TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    System::Threading::OpenProcessToken,
};

pub(super) fn local_pipe(name: &Path) -> io::Result<String> {
    let name = name.to_str().unwrap_or_default();
    if !(1..=64).contains(&name.len())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a pipe name of 1-64 ASCII letters, digits, underscores or hyphens",
        ));
    }
    Ok(format!(r"\\.\pipe\syna-mcp-{name}"))
}

pub(super) fn user_sid(process: windows_sys::Win32::Foundation::HANDLE) -> io::Result<String> {
    // Keep the variable-length SID storage aligned for TOKEN_USER.
    #[repr(C)]
    struct User {
        token: TOKEN_USER,
        sid: [u8; SECURITY_MAX_SID_SIZE as usize],
    }
    let mut user = std::mem::MaybeUninit::<User>::uninit();
    let mut token = null_mut();
    let mut size = 0;
    let mut sid = null_mut();
    // SAFETY: token is closed once after querying it. Read only the initialized
    // TOKEN_USER header on success. Its SID points into the live user buffer.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let ok = GetTokenInformation(
            token,
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of::<User>() as u32,
            &mut size,
        );
        let result = (ok == 0).then(io::Error::last_os_error);
        CloseHandle(token);
        if let Some(error) = result {
            return Err(error);
        }
        if ConvertSidToStringSidA((*user.as_ptr()).token.User.Sid, &mut sid) == 0 {
            return Err(io::Error::last_os_error());
        }
        let text = CStr::from_ptr(sid.cast()).to_string_lossy().into_owned();
        LocalFree(sid.cast());
        Ok(text)
    }
}
