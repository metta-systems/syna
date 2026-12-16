//! Private component stores. The world validates handles before mutation and
//! removes every attached component before returning a slot to the registry.

use crate::{Entity, registry::Registry};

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
                    .get_or_insert_with(|| vec![ABSENT; *page_size].into_boxed_slice());
                &mut page[index % *page_size]
            }
        }
    }
}

pub(super) struct SparseSet<T> {
    positions: Positions,
    entities: Vec<Entity>,
    values: Vec<T>,
}

impl<T> SparseSet<T> {
    pub(super) fn flat() -> Self {
        Self {
            positions: Positions::Flat(Vec::new()),
            entities: Vec::new(),
            values: Vec::new(),
        }
    }

    pub(super) fn paged(page_size: usize) -> Self {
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

    pub(super) fn get(&self, entity: Entity) -> Option<&T> {
        self.position(entity).map(|position| &self.values[position])
    }

    pub(super) fn insert(
        &mut self,
        registry: &Registry,
        entity: Entity,
        value: T,
    ) -> Result<Option<T>, T> {
        if !registry.contains(entity) {
            return Err(value);
        }
        let entry = self.positions.entry(entity.index as usize);
        if *entry != ABSENT {
            let position = *entry as usize;
            assert_eq!(
                self.entities[position], entity,
                "occupied by another generation"
            );
            return Ok(Some(std::mem::replace(&mut self.values[position], value)));
        }
        assert!(
            self.entities.len() < ABSENT as usize,
            "component store full"
        );
        *entry = self.entities.len() as u32;
        self.entities.push(entity);
        self.values.push(value);
        Ok(None)
    }

    pub(super) fn remove(&mut self, entity: Entity) -> Option<T> {
        let position = self.position(entity)?;
        *self.positions.entry(entity.index as usize) = ABSENT;
        self.entities.swap_remove(position);
        if let Some(moved) = self.entities.get(position) {
            *self.positions.entry(moved.index as usize) = position as u32;
        }
        Some(self.values.swap_remove(position))
    }

    pub(super) fn iter(&self) -> impl ExactSizeIterator<Item = (Entity, &T)> {
        self.entities.iter().copied().zip(&self.values)
    }
}

/// One bit per slot. The registry supplies the generation check.
#[derive(Default)]
pub(super) struct Markers {
    words: Vec<u64>,
}

impl Markers {
    fn bit(entity: Entity) -> (usize, u64) {
        let index = entity.index as usize;
        (index / 64, 1 << (index % 64))
    }

    pub(super) fn contains(&self, registry: &Registry, entity: Entity) -> bool {
        if !registry.contains(entity) {
            return false;
        }
        let (word, mask) = Self::bit(entity);
        self.words.get(word).is_some_and(|bits| bits & mask != 0)
    }

    pub(super) fn insert(&mut self, registry: &Registry, entity: Entity) -> bool {
        if !registry.contains(entity) {
            return false;
        }
        let (word, mask) = Self::bit(entity);
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        let added = self.words[word] & mask == 0;
        self.words[word] |= mask;
        added
    }

    pub(super) fn remove(&mut self, registry: &Registry, entity: Entity) -> bool {
        if !registry.contains(entity) {
            return false;
        }
        let (word, mask) = Self::bit(entity);
        let Some(bits) = self.words.get_mut(word) else {
            return false;
        };
        let removed = *bits & mask != 0;
        *bits &= !mask;
        removed
    }
}
