extern crate alloc;

#[cfg(feature = "runtime")]
mod frontend;
#[path = "../../common/keys.rs"]
mod keys;

#[cfg(feature = "runtime")]
use syna::slint;
#[cfg(feature = "runtime")]
use syna_declarative::syntax;

#[path = "../../markdown-common/declarative/mod.rs"]
mod reader;
#[cfg(feature = "desktop")]
#[path = "../../markdown-common/checks/replay.rs"]
mod replay;

use {markdown_common::SAMPLE, reader::Reader};

#[path = "../../markdown-common/checks/cli.rs"]
mod cli;

fn main() -> Result<(), String> {
    let options: cli::Options = argh::from_env();
    options.validate()?;
    #[cfg(feature = "headless")]
    {
        if let Some(directory) = &options.compare {
            return reader::commands::compare(directory);
        }
        if let (Some(script), Some(output)) = (&options.headless, &options.path) {
            return syna::headless::run_script(Reader::headless, script, output);
        }
    }
    #[cfg(not(feature = "desktop"))]
    return Err("use --headless or --compare, or enable desktop".into());
    #[cfg(feature = "desktop")]
    desktop(options)
}

#[cfg(feature = "desktop")]
fn desktop(args: cli::Options) -> Result<(), String> {
    #[cfg(feature = "inspect")]
    if args.inspect_trace {
        replay::inspect();
        return Ok(());
    }
    if args.gpu_stall {
        replay::gpu_stall();
        return Ok(());
    }
    if args.locales {
        replay::locales();
        return Ok(());
    }
    if args.typing {
        replay::typing(args.record);
        return Ok(());
    }
    if args.gpu_replay || args.replay {
        replay::run(args.gpu_replay, args.record);
        return Ok(());
    }
    let source = match args.path {
        None => SAMPLE.to_owned(),
        Some(path) => std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?,
    };
    let mut reader = Reader::new(source);
    reader.reduced = args.reduced_motion;
    reader.smoke = args.smoke;
    reader.clipboard = Box::<syna_host_winit::SystemClipboard>::default();
    let options = syna_host_winit::Options {
        title: reader.window_title(),
        size: syna::Size {
            width: 1000.,
            height: 760.,
        },
        minimum: syna::Size {
            width: 340.,
            height: 300.,
        },
        #[cfg(feature = "live-inspector")]
        inspector_fonts: Some(reader::fonts),
        #[cfg(feature = "live-inspector")]
        open_inspector: args.inspect,
    };
    syna_host_winit::run(reader, options)
}
