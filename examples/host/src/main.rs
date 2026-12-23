#[cfg(any(feature = "desktop", feature = "headless"))]
use host_demo::Counter;

/// Run the portable counter.
#[derive(argh::FromArgs)]
struct Options {
    /// close after the native smoke test
    #[argh(switch)]
    smoke: bool,
    /// run the embedded replay
    #[argh(switch)]
    headless: bool,
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    if options.smoke && (options.headless || !cfg!(feature = "desktop")) {
        return Err("--smoke requires desktop mode".into());
    }
    if options.headless && !cfg!(feature = "headless") {
        return Err("rebuild with --features headless".into());
    }
    #[cfg(feature = "headless")]
    if !cfg!(feature = "desktop") || options.headless {
        use syna::headless::{Hosted, parse, verify};
        let steps = parse(include_str!("../counter.kdl"))?;
        verify(|| Hosted::new(Counter::new(false)), &steps, None)?;
        println!("Headless replay passed");
        return Ok(());
    }
    #[cfg(feature = "desktop")]
    {
        let window = syna_host_winit::Options {
            title: "Syna host".into(),
            size: syna::Size {
                width: 440.,
                height: 240.,
            },
            #[cfg(feature = "live-inspector")]
            inspector_fonts: Some(host_demo::fonts),
            ..Default::default()
        };
        syna_host_winit::run(Counter::new(options.smoke), window)
    }
    #[cfg(not(feature = "desktop"))]
    Err("Enable desktop or headless".into())
}
