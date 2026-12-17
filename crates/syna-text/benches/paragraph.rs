use core::hint::black_box;
use std::time::Instant;
use syna_text::Text;

fn main() {
    let mut engine = Text::new(
        [
            epaint_default_fonts::HACK_REGULAR.into(),
            dejavu::sans::regular().into(),
        ],
        256 * 1024,
    )
    .unwrap();
    let mut samples = [Vec::new(), Vec::new(), Vec::new()];
    for count in 0..1000 {
        let text = format!("Count: {count} שלום مرحبا");
        for (sample, width) in samples.iter_mut().zip([300., 300., 90.]) {
            let start = Instant::now();
            black_box(engine.paragraph(&text, 18., 1., width));
            sample.push(start.elapsed().as_nanos());
        }
    }
    for (name, mut sample) in ["new text including line layout", "warm hit", "reflow"]
        .into_iter()
        .zip(samples)
    {
        sample.sort_unstable();
        println!("{name}: median {} ns, p95 {} ns", sample[500], sample[950]);
    }
    println!("{:?}", engine.stats());
}
