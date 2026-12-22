//! Run the same in-memory replay natively and in an import-free WASM module.
use {
    host_demo::Counter,
    syna::headless::{Hosted, Runner, Step, parse},
};

fn main() {
    let mut runner = Runner::new(Hosted::new(Counter::new(false)));
    let mut images = Vec::new();
    for step in parse(include_str!("../counter.kdl")).unwrap() {
        runner.step(&step).unwrap();
        if let Step::ExpectText(_) = step {
            let frame = runner.capture().unwrap();
            images.push(frame.image);
        }
    }
    assert_eq!(images.len(), 2);
    assert!(
        images[0].data_as_u8_slice() != images[1].data_as_u8_slice(),
        "counter did not repaint"
    );
}
