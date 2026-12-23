mod reader;

use {reader::Reader, std::path::PathBuf};

#[derive(argh::FromArgs)]
/// Read and annotate a PDF. With no path, open the bundled field guide.
struct Options {
    /// PDF to open
    #[argh(positional)]
    path: Option<PathBuf>,
    /// run a headless KDL replay
    #[argh(option)]
    headless: Option<PathBuf>,
    /// directory for replay captures
    #[argh(option, default = "PathBuf::from(\"target/pdf-window\")")]
    output: PathBuf,
    /// close after the first fully rendered frame
    #[argh(switch)]
    smoke: bool,
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    let (title, bytes) = if let Some(path) = options.path {
        (
            path.display().to_string(),
            std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?,
        )
    } else {
        ("Observation guide".into(), reader::SAMPLE.to_vec())
    };
    if let Some(script) = options.headless {
        #[cfg(feature = "headless")]
        return syna::headless::run_script(
            || syna::headless::Hosted::new(Reader::new(title.clone(), bytes.clone(), true, false)),
            &script,
            &options.output,
        );
        #[cfg(not(feature = "headless"))]
        {
            let _ = (script, options.output);
            return Err("Enable the headless feature".into());
        }
    }
    let app = Reader::new(title, bytes, false, options.smoke);
    #[cfg(feature = "desktop")]
    #[allow(clippy::needless_update)] // live-inspector adds optional host fields
    return syna_host_winit::run(
        app,
        syna_host_winit::Options {
            title: "Syna PDF".into(),
            size: syna::Size {
                width: 1180.,
                height: 820.,
            },
            minimum: syna::Size {
                width: 520.,
                height: 640.,
            },
            ..Default::default()
        },
    );
    #[cfg(not(feature = "desktop"))]
    {
        let _ = app;
        Err("Enable desktop or use --headless".into())
    }
}
