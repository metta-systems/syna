//! Private component stores. The world validates handles before mutation and
//! removes every attached component before returning a slot to the registry.

use {
    crate::{Component, Entity, Storage, registry::Registry},
    alloc::{boxed::Box, vec::Vec},
};

const ABSENT: u32 = u32::MAX;

enum Positions {
    Flat(Vec<u32>),
    Paged {
        page_size: usize,
        pages: Vec<Option<Box<[u32]>>>,
    },
}

impl Positions {
    fn get(&self, index: usize) -> Option<usize> {
        let position = match self {
            Self::Flat(entries) => *entries.get(index)?,
            Self::Paged { page_size, pages } => {
                pages.get(index / page_size)?.as_ref()?[index % page_size]
            }
        };
        (position != ABSENT).then_some(position as usize)
    }

    fn entry(&mut self, index: usize) -> &mut u32 {
        match self {
            Self::Flat(entries) => {
                if index >= entries.len() {
                    entries.resize(index + 1, ABSENT);
                }
                &mut entries[index]
            }
            Self::Paged { page_size, pages } => {
                let page_index = index / *page_size;
                if page_index >= pages.len() {
                    pages.resize_with(page_index + 1, || None);
                }
                let page = pages[page_index]
                    .get_or_insert_with(|| alloc::vec![ABSENT; *page_size].into_boxed_slice());
                &mut page[index % *page_size]
            }
        }
    }
}

struct SparseSet<T> {
    positions: Positions,
    entities: Vec<Entity>,
    values: Vec<T>,
}

impl<T> SparseSet<T> {
    fn flat() -> Self {
        Self {
            positions: Positions::Flat(Vec::new()),
            entities: Vec::new(),
            values: Vec::new(),
        }
    }

    fn paged(page_size: usize) -> Self {
        assert!(page_size > 0);
        Self {
            positions: Positions::Paged {
                page_size,
                pages: Vec::new(),
            },
            ..Self::flat()
        }
    }

    fn position(&self, entity: Entity) -> Option<usize> {
        let position = self.positions.get(entity.index as usize)?;
        (self.entities[position] == entity).then_some(position)
    }

    fn get(&self, entity: Entity) -> Option<&T> {
        self.position(entity).map(|position| &self.values[position])
    }

    fn insert(&mut self, entity: Entity, value: T) -> Option<T> {
        let entry = self.positions.entry(entity.index as usize);
        if *entry != ABSENT {
            let position = *entry as usize;
            assert_eq!(
                self.entities[position], entity,
                "occupied by another generation"
            );
            return Some(core::mem::replace(&mut self.values[position], value));
        }
        assert!(
            self.entities.len() < ABSENT as usize,
            "component store full"
        );
        *entry = self.entities.len() as u32;
        self.entities.push(entity);
        self.values.push(value);
        None
    }

    fn remove(&mut self, entity: Entity) -> Option<T> {
        let position = self.position(entity)?;
        *self.positions.entry(entity.index as usize) = ABSENT;
        self.entities.swap_remove(position);
        if let Some(moved) = self.entities.get(position) {
            *self.positions.entry(moved.index as usize) = position as u32;
        }
        Some(self.values.swap_remove(position))
    }

    fn iter(&self) -> impl ExactSizeIterator<Item = (Entity, &T)> {
        self.entities.iter().copied().zip(&self.values)
    }
}

/// One bit per slot. The registry supplies the generation check.
#[derive(Default)]
struct Markers {
    words: Vec<u64>,
}

impl Markers {
    fn bit(entity: Entity) -> (usize, u64) {
        let index = entity.index as usize;
        (index / 64, 1 << (index % 64))
    }

    fn contains(&self, entity: Entity) -> bool {
        let (word, mask) = Self::bit(entity);
        self.words.get(word).is_some_and(|bits| bits & mask != 0)
    }

    fn insert(&mut self, entity: Entity) -> bool {
        let (word, mask) = Self::bit(entity);
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        let added = self.words[word] & mask == 0;
        self.words[word] |= mask;
        added
    }

    fn remove(&mut self, entity: Entity) -> bool {
        let (word, mask) = Self::bit(entity);
        let Some(bits) = self.words.get_mut(word) else {
            return false;
        };
        let removed = *bits & mask != 0;
        *bits &= !mask;
        removed
    }

    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(word, &bits)| {
            let mut remaining = bits;
            core::iter::from_fn(move || {
                if remaining == 0 {
                    return None;
                }
                let offset = remaining.trailing_zeros() as usize;
                remaining &= remaining - 1;
                Some(word * 64 + offset)
            })
        })
    }
}

pub(super) trait ErasedStore: core::any::Any {
    #[cfg(feature = "inspect")]
    fn attached_type(&self, entity: Entity) -> Option<&'static str>;

    fn detach(&mut self, entity: Entity);
}

pub(super) struct Store<T> {
    backing: Backing<T>,
    pub(super) revision: u64,
}

enum Backing<T> {
    Sparse(SparseSet<T>),
    // A Vec of zero-sized values tracks ownership and count without allocating.
    Markers(Markers, Vec<T>),
}

impl<T: Component> ErasedStore for Store<T> {
    #[cfg(feature = "inspect")]
    fn attached_type(&self, entity: Entity) -> Option<&'static str> {
        self.get(entity).map(|_| core::any::type_name::<T>())
    }

    fn detach(&mut self, entity: Entity) {
        self.remove(entity);
    }
}

impl<T: Component> Store<T> {
    pub(super) fn new() -> Self {
        Self {
            revision: 0,
            backing: match T::STORAGE {
                Storage::Sparse => Backing::Sparse(SparseSet::flat()),
                Storage::Paged { page_size } => Backing::Sparse(SparseSet::paged(page_size)),
                Storage::Marker => {
                    assert_eq!(size_of::<T>(), 0, "marker components must be zero-sized");
                    Backing::Markers(Markers::default(), Vec::new())
                }
            },
        }
    }

    pub(super) fn len(&self) -> usize {
        match &self.backing {
            Backing::Sparse(set) => set.values.len(),
            Backing::Markers(_, values) => values.len(),
        }
    }

    pub(super) fn get(&self, entity: Entity) -> Option<&T> {
        match &self.backing {
            Backing::Sparse(set) => set.get(entity),
            Backing::Markers(bits, values) => bits.contains(entity).then(|| &values[0]),
        }
    }

    pub(super) fn insert(&mut self, entity: Entity, value: T) -> Option<T> {
        self.revision += 1;
        match &mut self.backing {
            Backing::Sparse(set) => set.insert(entity, value),
            Backing::Markers(bits, values) => {
                if bits.insert(entity) {
                    values.push(value);
                    None
                } else {
                    Some(core::mem::replace(&mut values[0], value))
                }
            }
        }
    }

    pub(super) fn remove(&mut self, entity: Entity) -> Option<T> {
        let removed = match &mut self.backing {
            Backing::Sparse(set) => set.remove(entity),
            Backing::Markers(bits, values) => bits.remove(entity).then(|| values.pop().unwrap()),
        };
        if removed.is_some() {
            self.revision += 1;
        }
        removed
    }

    pub(super) fn iter<'a>(
        &'a self,
        registry: &'a Registry,
    ) -> impl Iterator<Item = (Entity, &'a T)> {
        let (sparse, markers) = match &self.backing {
            Backing::Sparse(set) => (Some(set), None),
            Backing::Markers(bits, values) => (None, Some((bits, values))),
        };
        sparse
            .into_iter()
            .flat_map(SparseSet::iter)
            .chain(markers.into_iter().flat_map(move |(bits, values)| {
                bits.indices()
                    .map(move |index| (registry.live_at(index).unwrap(), &values[0]))
            }))
    }
}
