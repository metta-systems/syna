fn main() {
    let sans = include_bytes!("../../common/fonts/DejaVuSans.ttf");
    let tamil = include_bytes!("../../common/fonts/NotoSansTamil.ttf");
    println!("{:016x}", counter::shaping::replay(sans, tamil));
    #[cfg(feature = "render")]
    {
        let mut frame = Vec::new();
        let signature = counter::render::replay_presented(sans, tamil, |pixels, _| {
            frame.clear();
            frame.extend_from_slice(pixels);
        });
        println!("{signature:016x}");
        if let Some(path) = std::env::var_os("SYNA_REFERENCE_PPM") {
            let [width, height] = counter::render::SIZE;
            let mut reference = format!("P6\n{width} {height}\n255\n").into_bytes();
            for [red, green, blue, alpha] in frame {
                reference
                    .extend([red, green, blue].map(|channel| channel.saturating_add(255 - alpha)));
            }
            std::fs::write(path, reference).unwrap();
        }
    }
}
