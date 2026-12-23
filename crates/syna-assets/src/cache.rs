use {
    alloc::collections::BTreeMap,
    syna_core::{Bitmap, PaintStyle},
};

/// Least-recently-used storage for transient bitmaps, independent of named assets.
/// Charges RGBA bytes per entry. Eviction releases only the cache's reference.
pub struct BitmapCache<K> {
    entries: BTreeMap<K, (u64, Bitmap)>,
    order: BTreeMap<u64, K>,
    clock: u64,
    budget: usize,
    used: usize,
}

impl<K: Ord + Clone> BitmapCache<K> {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            order: BTreeMap::new(),
            clock: 0,
            budget,
            used: 0,
        }
    }

    pub fn used_bytes(&self) -> usize {
        self.used
    }

    pub fn budget(&self) -> usize {
        self.budget
    }

    /// Inspect an entry without changing eviction order.
    pub fn peek(&self, key: &K) -> Option<&Bitmap> {
        self.entries.get(key).map(|(_, bitmap)| bitmap)
    }

    pub fn get(&mut self, key: &K) -> Option<&Bitmap> {
        let (stamp, bitmap) = self.entries.get_mut(key)?;
        let owned = self.order.remove(stamp).unwrap();
        self.clock += 1;
        *stamp = self.clock;
        self.order.insert(*stamp, owned);
        Some(bitmap)
    }

    /// Reject invalid or oversized replacements without evicting any entry.
    pub fn insert(&mut self, key: K, bitmap: Bitmap) -> Result<(), &'static str> {
        if !(PaintStyle::BITMAP.validate)(&bitmap) {
            return Err("invalid bitmap");
        }
        let bytes = bitmap.pixels.len();
        if bytes > self.budget {
            return Err("bitmap exceeds cache budget");
        }
        self.remove(&key);
        while self.used > self.budget - bytes {
            let (_, oldest) = self.order.pop_first().unwrap();
            self.used -= self.entries.remove(&oldest).unwrap().1.pixels.len();
        }
        self.used += bytes;
        self.clock += 1;
        self.order.insert(self.clock, key.clone());
        self.entries.insert(key, (self.clock, bitmap));
        Ok(())
    }

    pub fn remove(&mut self, key: &K) -> Option<Bitmap> {
        let (stamp, bitmap) = self.entries.remove(key)?;
        self.order.remove(&stamp);
        self.used -= bitmap.pixels.len();
        Some(bitmap)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used = 0;
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        alloc::{sync::Arc, vec},
    };

    fn image(width: u16) -> Bitmap {
        Bitmap {
            width,
            height: 1,
            pixels: vec![255; usize::from(width) * 4].into(),
        }
    }

    #[test]
    fn eviction_obeys_reads_and_preserves_retained_pixels() {
        let mut cache = BitmapCache::new(12);
        cache.insert("page", image(2)).unwrap();
        cache.insert("tile", image(1)).unwrap();
        let retained = cache.get(&"page").unwrap().clone();
        let weak = Arc::downgrade(&retained.pixels);
        cache.insert("next", image(1)).unwrap();
        assert!(cache.get(&"tile").is_none());
        assert_eq!(cache.used_bytes(), 12);
        cache.insert("next", image(3)).unwrap();
        assert!(cache.get(&"page").is_none());
        assert_eq!(weak.strong_count(), 1);
        drop(retained);
        assert!(weak.upgrade().is_none());
        cache.clear();
        assert_eq!(cache.used_bytes(), 0);
    }

    #[test]
    fn failed_replacement_preserves_contents_and_accounting() {
        let mut cache = BitmapCache::new(8);
        cache.insert(1, image(2)).unwrap();
        assert!(cache.insert(1, image(0)).is_err());
        assert!(cache.insert(1, image(3)).is_err());
        assert_eq!(cache.get(&1).unwrap().width, 2);
        cache.insert(1, image(1)).unwrap();
        assert_eq!(cache.used_bytes(), 4);
        cache.remove(&1).unwrap();
        assert_eq!(cache.used_bytes(), 0);
    }
}
