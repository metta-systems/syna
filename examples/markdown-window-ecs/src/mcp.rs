extern crate alloc;

#[path = "../../common/keys.rs"]
mod keys;
#[allow(
    dead_code,
    reason = "This entry point shares the reader but omits desktop profiling and replay commands."
)]
mod reader;

use {markdown_common::SAMPLE, reader::Reader};

/// Serve a single Markdown reader over the Model Context Protocol.
#[derive(argh::FromArgs)]
struct Options {
    /// serve over stdio with a virtual viewport and memory clipboard
    #[argh(switch)]
    headless: bool,
    /// listen locally using a fresh Unix directory or a short Windows pipe name
    #[argh(option)]
    listen: Option<std::path::PathBuf>,
    /// optional local Markdown document instead of the bundled sample
    #[argh(positional)]
    path: Option<std::path::PathBuf>,
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    let source = match options.path {
        Some(path) => std::fs::read_to_string(path).map_err(|error| error.to_string())?,
        None => SAMPLE.to_owned(),
    };
    let mut reader = Reader::with_gender(source, markdown_common::EDITOR_GENDER);
    let size = syna::Size {
        width: 1000.,
        height: 760.,
    };
    if options.headless {
        if options.listen.is_some() {
            return Err("--listen requires a native window".into());
        }
        reader.reduced = true;
        return syna_mcp::headless(reader, size);
    }
    #[cfg(feature = "desktop")]
    {
        let endpoint = match options.listen {
            None => syna_mcp::Endpoint::Stdio,
            #[cfg(any(unix, windows))]
            Some(directory) => syna_mcp::Endpoint::Listen(directory),
            #[cfg(not(any(unix, windows)))]
            Some(_) => return Err("--listen requires Unix or Windows".into()),
        };
        let window = syna_host_winit::Options {
            title: reader.window_title(),
            size,
            minimum: syna::Size {
                width: 340.,
                height: 300.,
            },
            #[cfg(feature = "live-inspector")]
            inspector_fonts: Some(reader::fonts),
            #[cfg(feature = "live-inspector")]
            open_inspector: false,
        };
        syna_host_winit::run_with_mcp(reader, window, endpoint)
    }
    #[cfg(not(feature = "desktop"))]
    Err("use --headless or enable desktop".into())
}
