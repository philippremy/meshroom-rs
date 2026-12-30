//! Disjoint sets (union-find).

/// Items from 0 in disjoint sets, joined one pair at a time.
pub struct DisjointSets {
    parent: Vec<u32>,
    size: Vec<u32>,
}

impl DisjointSets {
    /// Each item in a set of its own.
    pub fn new(count: usize) -> Self {
        let last = u32::try_from(count).expect("items are numbered in 32 bits");
        Self {
            parent: (0..last).collect(),
            size: vec![1; count],
        }
    }

    pub fn is_root(&self, item: usize) -> bool {
        self.parent[item] as usize == item
    }

    /// The item that stands for the set.
    pub fn root(&mut self, mut item: usize) -> usize {
        while !self.is_root(item) {
            self.parent[item] = self.parent[self.parent[item] as usize];
            item = self.parent[item] as usize;
        }
        item
    }

    /// Joins the sets of two items. The larger set's root stays; of equal ones, that of the
    /// second, as in LEMON's `UnionFindEnum`. Returns the root that stays and the one that does
    /// not, or `None` if they were in one set.
    pub fn join(&mut self, a: usize, b: usize) -> Option<(usize, usize)> {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return None;
        }
        let (kept, absorbed) = if self.size[a] > self.size[b] {
            (a, b)
        } else {
            (b, a)
        };
        self.parent[absorbed] = kept as u32;
        self.size[kept] += self.size[absorbed];
        Some((kept, absorbed))
    }

    /// How many items are in the item's set.
    pub fn size(&mut self, item: usize) -> usize {
        let root = self.root(item);
        self.size[root] as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_join_and_count() {
        let mut groups = DisjointSets::new(6);
        groups.join(0, 1);
        groups.join(1, 2);
        groups.join(4, 5);
        assert_eq!(groups.size(0), 3);
        assert_eq!(groups.size(2), 3);
        assert_eq!(groups.size(3), 1);
        assert_eq!(groups.size(5), 2);
    }
}
