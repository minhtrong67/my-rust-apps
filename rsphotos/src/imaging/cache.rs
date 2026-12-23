//! A small least-recently-used cache with a cost budget.
use std::{collections::HashMap, hash::Hash};

pub struct Lru<K, V> {
    map: HashMap<K, (V, usize, u64)>,
    used: usize,
    tick: u64,
}

impl<K: Clone + Eq + Hash, V> Lru<K, V> {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
            used: 0,
            tick: 0,
        }
    }
    pub fn get(&self, k: &K) -> Option<&V> {
        self.map.get(k).map(|e| &e.0)
    }
    pub fn contains(&self, k: &K) -> bool {
        self.map.contains_key(k)
    }
    pub fn touch(&mut self, k: &K) {
        self.tick += 1;
        if let Some(e) = self.map.get_mut(k) {
            e.2 = self.tick;
        }
    }
    /// Insert and return the values pushed out, so the caller can free GPU textures.
    /// Entries named in `keep` are never evicted.
    pub fn insert(&mut self, k: K, v: V, cost: usize, budget: usize, keep: &[K]) -> Vec<V> {
        let mut evicted: Vec<V> = self.remove(&k).into_iter().collect();
        self.tick += 1;
        self.used += cost;
        self.map.insert(k.clone(), (v, cost, self.tick));
        while self.used > budget {
            let oldest = self
                .map
                .iter()
                .filter(|(key, _)| **key != k && !keep.contains(key))
                .min_by_key(|(_, e)| e.2)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else { break };
            evicted.extend(self.remove(&oldest));
        }
        evicted
    }
    pub fn remove(&mut self, k: &K) -> Option<V> {
        self.map.remove(k).map(|(v, cost, _)| {
            self.used -= cost;
            v
        })
    }
    pub fn drain(&mut self) -> Vec<V> {
        self.used = 0;
        self.map.drain().map(|(_, e)| e.0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Lru;

    #[test]
    fn evicts_least_recent_but_keeps_pinned() {
        let mut c = Lru::new();
        c.insert(1, 'a', 4, 10, &[]);
        c.insert(2, 'b', 4, 10, &[]);
        c.touch(&1);
        assert_eq!(c.insert(3, 'c', 4, 10, &[]), vec!['b']);
        assert_eq!(c.insert(4, 'd', 4, 10, &[1]), vec!['c']);
    }
}
