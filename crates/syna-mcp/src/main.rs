/// Bridge an MCP client's stdio to an opted-in Syna application.
#[derive(argh::FromArgs)]
struct Options {
    /// private directory created by the application's MCP listener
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
    #[cfg(not(unix))]
    {
        let _ = options;
        Err(std::io::Error::other("Attachment requires a Unix socket"))
    }
}
