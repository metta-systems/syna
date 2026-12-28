fn main() {
    let signature = counter::shaping::replay(
        include_bytes!("../../common/fonts/DejaVuSans.ttf"),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf"),
    );
    println!("{signature:016x}");
}
