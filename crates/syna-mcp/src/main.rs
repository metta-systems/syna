#[cfg(windows)]
mod windows_local;

/// Bridge an MCP client's stdio to an opted-in Syna application.
#[derive(argh::FromArgs)]
struct Options {
    /// listener directory on Unix or short pipe name on Windows
    #[argh(option)]
    attach: std::path::PathBuf,
}

// Keep request and response forwarding independent of Linux's pipe/socket
// splice path. Each side can be waiting for a reply before sending more.
#[cfg(unix)]
fn forward(mut input: impl std::io::Read, mut output: impl std::io::Write) -> std::io::Result<()> {
    let mut buffer = [0; 8192];
    loop {
        match input.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => output.write_all(&buffer[..n])?,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(windows)]
fn verify_server(pipe: &tokio::net::windows::named_pipe::NamedPipeClient) -> std::io::Result<()> {
    use {
        std::{
            io,
            os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        windows_sys::Win32::System::{
            Pipes::GetNamedPipeServerProcessId,
            Threading::{GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    // A different account might have claimed the name before the app started.
    // SAFETY: pipe remains open, and the successful OpenProcess handle is owned once.
    unsafe {
        let mut pid = 0;
        if GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) == 0 {
            return Err(io::Error::last_os_error());
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        let process = OwnedHandle::from_raw_handle(process);
        if windows_local::user_sid(process.as_raw_handle())?
            != windows_local::user_sid(GetCurrentProcess())?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "MCP server belongs to a different account",
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn bridge(name: &str) -> std::io::Result<()> {
    use tokio::{
        io::{self, AsyncWriteExt},
        net::windows::named_pipe::ClientOptions,
    };

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()?;
    let result = runtime.block_on(async {
        let pipe = ClientOptions::new().open(name)?;
        verify_server(&pipe)?;
        let (mut reader, mut writer) = io::split(pipe);
        let mut input = io::stdin();
        let mut output = io::stdout();
        // Named pipes have no write half-close. Either EOF ends this attachment.
        tokio::select! {
            result = io::copy(&mut input, &mut writer) => { result?; }
            result = io::copy(&mut reader, &mut output) => { result?; }
        }
        output.flush().await
    });
    // A disconnected server must not wait on a blocking console read.
    runtime.shutdown_background();
    result
}

fn main() -> std::io::Result<()> {
    let options: Options = argh::from_env();
    #[cfg(unix)]
    {
        use std::{io, net::Shutdown, os::unix::net::UnixStream};
        let reader = UnixStream::connect(options.attach.join("mcp.sock"))?;
        let writer = reader.try_clone()?;
        std::thread::spawn(move || {
            let _ = forward(io::stdin().lock(), &writer);
            let _ = writer.shutdown(Shutdown::Write);
        });
        forward(reader, io::stdout().lock())
    }
    #[cfg(windows)]
    {
        bridge(&windows_local::local_pipe(&options.attach)?)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = options.attach;
        Err(std::io::Error::other("Attachment requires Unix or Windows"))
    }
}
