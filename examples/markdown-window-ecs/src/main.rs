extern crate alloc;
#[path = "../../common/keys.rs"]
mod keys;
mod reader;
#[cfg(feature = "desktop")]
#[path = "../../markdown-common/checks/replay.rs"]
mod replay;

use markdown_common::SAMPLE;
use reader::Reader;
fn main() {
    #[cfg(feature = "headless")]
    if std::env::args().nth(1).as_deref() == Some("--compare") {
        let directory = std::env::args_os()
            .nth(2)
            .expect("--compare OUTPUT_DIRECTORY");
        reader::commands::compare(std::path::Path::new(&directory)).unwrap();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--headless") {
        #[cfg(feature = "headless")]
        let result = syna::headless::cli(Reader::headless);
        #[cfg(not(feature = "headless"))]
        let result: Result<(), String> = Err("rebuild with --features headless".into());
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(not(feature = "desktop"))]
    panic!("Use --headless or enable desktop");
    #[cfg(feature = "desktop")]
    desktop();
}
#[cfg(feature = "desktop")]
fn desktop() {
    let reduced = std::env::args().any(|arg| arg == "--reduced-motion");
    let argument = std::env::args().skip(1).find(|arg| {
        arg != "--reduced-motion"
            && !(cfg!(feature = "inspect") && arg == "--record")
            && !(cfg!(feature = "live-inspector") && arg == "--inspect")
    });
    let source = match argument.as_deref() {
        #[cfg(feature = "inspect")]
        Some("--inspect-trace") => return replay::inspect(),
        #[cfg(not(feature = "live-inspector"))]
        Some("--inspect") => {
            eprintln!("Enable the live-inspector feature to open the inspector window.");
            return;
        }
        #[cfg(not(feature = "inspect"))]
        Some("--inspect-trace" | "--record") => {
            eprintln!("Enable the inspect feature to record a trace.");
            return;
        }
        Some("--gpu-stall") => return replay::gpu_stall(),
        Some("--locales") => return replay::locales(),
        Some("--typing") => return replay::typing(),
        Some("--gpu-replay") => return replay::run(true),
        Some("--replay") => return replay::run(false),
        Some("--smoke") | None => SAMPLE.to_owned(),
        Some(path) => {
            std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path} {error}"))
        }
    };
    let mut reader = Reader::new(source);
    reader.reduced = reduced;
    reader.smoke = argument.as_deref() == Some("--smoke");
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
        open_inspector: std::env::args().any(|arg| arg == "--inspect"),
    };
    syna_host_winit::run(reader, options).unwrap();
}
