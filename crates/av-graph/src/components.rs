//! Parts of graphs, given as lists of edges.

use std::collections::{BTreeMap, BTreeSet};

use av_core::IndexT;

/// The neighbours of each node, one entry for each edge, with the edge's number.
type Neighbours = BTreeMap<IndexT, Vec<(IndexT, usize)>>;

fn neighbours(edges: &[(IndexT, IndexT)]) -> Neighbours {
    let mut found = Neighbours::new();
    for (number, &(a, b)) in edges.iter().enumerate() {
        found.entry(a).or_default().push((b, number));
        found.entry(b).or_default().push((a, number));
    }
    found
}

/// The nodes of the largest part of the graph whose nodes are all connected. Of several as
/// large, the one with the smallest node.
pub fn largest_component(edges: &[(IndexT, IndexT)]) -> BTreeSet<IndexT> {
    largest_without(edges, &BTreeSet::new())
}

/// The same for parts that stay connected whichever single edge is taken away. Edges between
/// the same two nodes count as one.
pub fn largest_two_edge_component(edges: &[(IndexT, IndexT)]) -> BTreeSet<IndexT> {
    let distinct: BTreeSet<(IndexT, IndexT)> = edges
        .iter()
        .filter(|(a, b)| a != b)
        .map(|&(a, b)| (a.min(b), a.max(b)))
        .collect();
    let edges: Vec<_> = distinct.into_iter().collect();
    largest_without(&edges, &bridges(&edges))
}

fn largest_without(edges: &[(IndexT, IndexT)], removed: &BTreeSet<usize>) -> BTreeSet<IndexT> {
    let graph = neighbours(edges);
    let mut seen = BTreeSet::new();
    let mut largest = BTreeSet::new();
    for &start in graph.keys() {
        if !seen.insert(start) {
            continue;
        }
        let mut part = BTreeSet::from([start]);
        let mut open = vec![start];
        while let Some(node) = open.pop() {
            for (next, edge) in &graph[&node] {
                if !removed.contains(edge) && seen.insert(*next) {
                    part.insert(*next);
                    open.push(*next);
                }
            }
        }
        if part.len() > largest.len() {
            largest = part;
        }
    }
    largest
}

/// The numbers of the edges without which their part falls in two.
fn bridges(edges: &[(IndexT, IndexT)]) -> BTreeSet<usize> {
    let graph = neighbours(edges);
    let mut found = BTreeSet::new();
    // When each node was reached, and the earliest node its subtree has another way to.
    let mut reached: BTreeMap<IndexT, usize> = BTreeMap::new();
    let mut lowest: BTreeMap<IndexT, usize> = BTreeMap::new();
    for &start in graph.keys() {
        if reached.contains_key(&start) {
            continue;
        }
        reached.insert(start, reached.len());
        lowest.insert(start, reached[&start]);
        // The node, the edge it was reached by, and how many of its edges are done.
        let mut path = vec![(start, None, 0)];
        while let Some((node, by, done)) = path.last_mut() {
            let (node, by) = (*node, *by);
            if let Some(&(next, edge)) = graph[&node].get(*done) {
                *done += 1;
                if Some(edge) == by {
                    continue;
                }
                if let Some(&at) = reached.get(&next) {
                    let low = lowest[&node].min(at);
                    lowest.insert(node, low);
                } else {
                    reached.insert(next, reached.len());
                    lowest.insert(next, reached[&next]);
                    path.push((next, Some(edge), 0));
                }
                continue;
            }
            path.pop();
            if let (Some(&(parent, ..)), Some(edge)) = (path.last(), by) {
                if lowest[&node] > reached[&parent] {
                    found.insert(edge);
                }
                let low = lowest[&parent].min(lowest[&node]);
                lowest.insert(parent, low);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_a_graph() {
        // A ring of four, a chain of three hanging from it, and a triangle elsewhere.
        let edges = [
            (1, 2),
            (2, 3),
            (3, 4),
            (4, 1),
            (4, 5),
            (5, 6),
            (6, 7),
            (6, 5),
            (20, 21),
            (21, 22),
            (22, 20),
        ];
        assert_eq!(largest_component(&edges), (1..=7).collect());
        assert_eq!(largest_two_edge_component(&edges), (1..=4).collect());
        assert_eq!(largest_two_edge_component(&edges[8..]), (20..=22).collect());
        assert_eq!(largest_two_edge_component(&[]), BTreeSet::new());
    }
}
