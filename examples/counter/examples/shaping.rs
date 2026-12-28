fn main() {
    let sans = include_bytes!("../../common/fonts/DejaVuSans.ttf");
    let tamil = include_bytes!("../../common/fonts/NotoSansTamil.ttf");
    println!("{:016x}", counter::shaping::replay(sans, tamil));
    #[cfg(feature = "render")]
    println!("{:016x}", counter::render::replay(sans, tamil));
}
