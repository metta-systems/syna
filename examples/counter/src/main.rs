fn main() {
    for frame in counter::replay() {
        println!(
            "{} (size {}) {:?} passes {:?} wakeup {:?}",
            frame.output.accessible_name,
            frame.size,
            frame.output.bounds,
            frame.passes,
            frame.wakeup
        );
    }
}
