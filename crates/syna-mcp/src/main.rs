/// Bridge an MCP client's stdio to an opted-in Syna application.
#[derive(argh::FromArgs)]
struct Options {
    /// private directory created by the application's MCP listener
    #[argh(option)]
    attach: std::path::PathBuf,
}

fn main() -> std::io::Result<()> {
    let options: Options = argh::from_env();
    #[cfg(unix)]
    {
        use std::{io, net::Shutdown, os::unix::net::UnixStream};
        let mut reader = UnixStream::connect(options.attach.join("mcp.sock"))?;
        let mut writer = reader.try_clone()?;
        std::thread::spawn(move || {
            let _ = io::copy(&mut io::stdin().lock(), &mut writer);
            let _ = writer.shutdown(Shutdown::Write);
        });
        io::copy(&mut reader, &mut io::stdout().lock())?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = options;
        Err(std::io::Error::other("Attachment requires a Unix socket"))
    }
}
