//! An insertion-ordered map: the Python analysis keeps its results in dicts,
//! and their insertion order reaches its output.

use std::collections::BTreeMap;

/// A map that iterates in insertion order, like a Python dict.
///
/// Re-inserting a key replaces its value and keeps its first position, as a
/// dict does. Lookups go through a sorted index, so [`IndexMap::sorted_iter`]
/// also gives Python's `sorted(d.items())` without sorting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexMap<K: Ord + Clone, V> {
    index: BTreeMap<K, usize>,
    entries: Vec<(K, V)>,
}

impl<K: Ord + Clone, V> Default for IndexMap<K, V> {
    fn default() -> Self {
        IndexMap {
            index: BTreeMap::new(),
            entries: Vec::new(),
        }
    }
}

impl<K: Ord + Clone, V> IndexMap<K, V> {
    /// An empty map.
    pub fn new() -> Self {
        IndexMap::default()
    }

    /// The number of keys.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the map has no key.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether `key` is in the map.
    pub fn contains_key(&self, key: &K) -> bool {
        self.index.contains_key(key)
    }

    /// The value of `key`, if present.
    pub fn get(&self, key: &K) -> Option<&V> {
        self.index
            .get(key)
            .map(|&position| &self.entries[position].1)
    }

    /// The value of `key` for modification, if present.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let position = *self.index.get(key)?;
        Some(&mut self.entries[position].1)
    }

    /// The key and value inserted `position`-th (from 0), if any.
    pub fn get_index(&self, position: usize) -> Option<(&K, &V)> {
        self.entries.get(position).map(|(key, value)| (key, value))
    }

    /// The insertion position of `key`, if present.
    pub fn position(&self, key: &K) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// Sets `key` to `value`, like `d[key] = value`: a new key goes last, an
    /// existing key keeps its position.
    pub fn insert(&mut self, key: K, value: V) {
        match self.index.get(&key) {
            Some(&position) => self.entries[position].1 = value,
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    /// Like Python's `d.setdefault(key, default())`: inserts `default()` when
    /// `key` is missing, and returns the value of `key` for modification.
    pub fn setdefault(&mut self, key: K, default: impl FnOnce() -> V) -> &mut V {
        let position = match self.index.get(&key) {
            Some(&position) => position,
            None => {
                let position = self.entries.len();
                self.index.insert(key.clone(), position);
                self.entries.push((key, default()));
                position
            }
        };
        &mut self.entries[position].1
    }

    /// The keys and values in insertion order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> + ExactSizeIterator {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    /// The keys in insertion order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + ExactSizeIterator {
        self.entries.iter().map(|(key, _)| key)
    }

    /// The values in insertion order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> + ExactSizeIterator {
        self.entries.iter().map(|(_, value)| value)
    }

    /// The values in insertion order, for modification.
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut V> + ExactSizeIterator {
        self.entries.iter_mut().map(|(_, value)| value)
    }

    /// The keys in ascending order, like Python's `sorted(d)`.
    pub fn sorted_keys(&self) -> impl DoubleEndedIterator<Item = &K> + ExactSizeIterator {
        self.index.keys()
    }

    /// The keys and values in ascending key order, like `sorted(d.items())`.
    pub fn sorted_iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> + ExactSizeIterator {
        self.index
            .iter()
            .map(|(key, &position)| (key, &self.entries[position].1))
    }

    /// Removes every key, like `d.clear()`.
    pub fn clear(&mut self) {
        self.index.clear();
        self.entries.clear();
    }
}

impl<K: Ord + Clone, V> FromIterator<(K, V)> for IndexMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iterator: I) -> Self {
        let mut map = IndexMap::new();
        for (key, value) in iterator {
            map.insert(key, value);
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> IndexMap<i32, &'static str> {
        let mut map = IndexMap::new();
        map.insert(3, "a");
        map.insert(1, "b");
        map.insert(3, "c");
        map
    }

    #[test]
    fn reinsertion_keeps_the_first_position() {
        let map = sample();
        assert_eq!(map.iter().collect::<Vec<_>>(), vec![(&3, &"c"), (&1, &"b")]);
        assert_eq!(map.keys().collect::<Vec<_>>(), vec![&3, &1]);
        assert_eq!(map.values().collect::<Vec<_>>(), vec![&"c", &"b"]);
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn sorted_views_order_by_key() {
        let map = sample();
        assert_eq!(map.sorted_keys().collect::<Vec<_>>(), vec![&1, &3]);
        assert_eq!(
            map.sorted_iter().collect::<Vec<_>>(),
            vec![(&1, &"b"), (&3, &"c")]
        );
    }

    #[test]
    fn setdefault_inserts_only_missing_keys() {
        let mut map = sample();
        map.setdefault(2, || "d");
        *map.setdefault(1, || "e") = "f";
        assert_eq!(map.values().collect::<Vec<_>>(), vec![&"c", &"f", &"d"]);
    }

    #[test]
    fn lookups_and_positions() {
        let mut map = sample();
        assert!(map.contains_key(&1) && !map.contains_key(&2));
        assert_eq!(map.get(&3), Some(&"c"));
        assert_eq!(map.position(&1), Some(1));
        assert_eq!(map.get_index(0), Some((&3, &"c")));
        *map.get_mut(&1).unwrap() = "z";
        for value in map.values_mut() {
            *value = "v";
        }
        assert_eq!(map.get(&1), Some(&"v"));
        map.clear();
        assert!(map.is_empty() && map.get_mut(&1).is_none());
    }

    #[test]
    fn collects_from_pairs() {
        let map: IndexMap<i32, i32> = [(2, 1), (1, 2), (2, 3)].into_iter().collect();
        assert_eq!(map.iter().collect::<Vec<_>>(), vec![(&2, &3), (&1, &2)]);
        assert_eq!(IndexMap::<i32, i32>::new(), IndexMap::default());
    }
}
