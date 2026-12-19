use host_demo::Counter;
fn main() -> Result<(), String> {
    #[cfg(feature = "headless")]
    if !cfg!(feature = "desktop") || std::env::args().any(|arg| arg == "--headless") {
        use syna::headless::{Hosted, parse, verify};
        let steps = parse(include_str!("../counter.kdl"))?;
        verify(|| Hosted::new(Counter::new(false)), &steps, None)?;
        println!("Headless replay passed");
        return Ok(());
    }
    #[cfg(feature = "desktop")]
    {
        let options = syna_host_winit::Options {
            title: "Syna host".into(),
            size: syna::Size {
                width: 440.,
                height: 240.,
            },
            #[cfg(feature = "live-inspector")]
            inspector_fonts: Some(host_demo::fonts),
            ..Default::default()
        };
        syna_host_winit::run(
            Counter::new(std::env::args().any(|arg| arg == "--smoke")),
            options,
        )
    }
    #[cfg(not(feature = "desktop"))]
    Err("Enable desktop or headless".into())
}
