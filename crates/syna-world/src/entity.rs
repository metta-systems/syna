use core::num::NonZeroU32;

/// A compact handle local to the world that created it.
///
/// Different worlds can issue identical handles. Always use an entity with
/// its originating world, including when comparing or hashing handles.
#[derive(Clone, Copy, Debug, Eq, PartialOrd, Ord, Hash, PartialEq)]
pub struct Entity {
    pub(crate) index: u32,
    pub(crate) generation: NonZeroU32,
}

const _: () = assert!(size_of::<Entity>() == 8);

#[cfg(feature = "inspect")]
impl Entity {
    pub fn identity(self) -> (u32, u32) {
        (self.index, self.generation.get())
    }
}
