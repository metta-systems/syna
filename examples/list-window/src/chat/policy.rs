#[cfg_attr(feature = "dev", syna::patchable)]
pub mod behavior {
    pub fn next_language(current: usize, total: usize) -> usize {
        (current + 1) % total
    }

    pub fn panel(color: u32) -> u32 {
        color
    }
}
