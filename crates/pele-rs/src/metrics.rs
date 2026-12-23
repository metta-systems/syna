// Pele src/text/metrics.ts, unpacked Arial advances in thousandths of an em.
const REGULAR: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

// Match the headless measurer in Pele src/text/measurer.ts. Each non-BMP
// scalar contributes one wide advance (a high surrogate and a zero-width low).
fn measure(text: &str, size: f64, advances: &[u16; 95]) -> f64 {
    let units: u64 = text
        .chars()
        .map(|character| match character as u32 {
            0..=31 | 0xad | 0x300..=0x36f | 0x200b..=0x200f | 0xfe00..=0xfe0f | 0xfeff => 0,
            code @ 32..=126 => u64::from(advances[code as usize - 32]),
            0x1100..=0x115f
            | 0x2e80..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe30..=0xfe4f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x10000.. => 1000,
            _ => 580,
        })
        .sum();
    units as f64 * size / 1000.
}

pub(crate) fn width(text: &str, size: f64) -> f64 {
    measure(text, size, &REGULAR)
}

pub(crate) fn bold_width(text: &str, size: f64) -> f64 {
    measure(text, size, &BOLD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_pele_advances_for_weight_and_unicode() {
        assert_eq!(width("A", 1000.), 667.);
        assert_eq!(bold_width("A", 1000.), 722.);
        assert_eq!(width("界🦀e\u{301}", 1000.), 2556.);
    }
}
