//! The minimum cut of a graph by the algorithm of Boykov and Kolmogorov, which upstream takes
//! from Boost.Graph: two search trees grow from the source and the sink until they meet, the
//! path is saturated, and the trees heal where the path cut them.
//!
//! Each node has one terminal link, to the source or the sink, as upstream nets them.

use std::collections::VecDeque;

const NONE: u32 = u32::MAX;
const TERMINAL: u32 = u32::MAX - 1;
const ORPHAN: u32 = u32::MAX - 2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tree {
    Free,
    Source,
    Sink,
}

pub struct MaxFlow {
    /// Per node, the capacity to the terminal: positive from the source, negative to the sink.
    terminal: Vec<f32>,
    /// The arcs in pairs: the edge a to b, then the one back.
    tails: Vec<u32>,
    heads: Vec<u32>,
    capacity: Vec<f32>,
    tree: Vec<Tree>,
}

impl MaxFlow {
    pub fn new(nodes: usize) -> Self {
        Self {
            terminal: vec![0.0; nodes],
            tails: Vec::new(),
            heads: Vec::new(),
            capacity: Vec::new(),
            tree: vec![Tree::Free; nodes],
        }
    }

    /// The weight of the links of a node to the source and the sink; only their difference counts.
    pub fn add_node(&mut self, node: usize, source: f32, sink: f32) {
        debug_assert!(source >= 0.0 && sink >= 0.0);
        self.terminal[node] = source - sink;
    }

    /// An edge with its capacity, and that of the one back.
    pub fn add_edge(&mut self, a: usize, b: usize, capacity: f32, back: f32) {
        debug_assert!(capacity >= 0.0 && back >= 0.0);
        self.tails.extend([a as u32, b as u32]);
        self.heads.extend([b as u32, a as u32]);
        self.capacity.extend([capacity, back]);
    }

    /// Whether a node is on the sink's side of the cut, "full" in the tetrahedralisation.
    pub fn is_sink_side(&self, node: usize) -> bool {
        self.tree[node] == Tree::Sink
    }

    /// Whether a node can still be reached from the source. A node that is on neither side can
    /// go to either at no cost.
    pub fn is_source_side(&self, node: usize) -> bool {
        self.tree[node] == Tree::Source
    }

    /// Computes the maximum flow, and with it the cut.
    pub fn compute(&mut self) -> f32 {
        let n = self.terminal.len();
        let arcs = self.heads.len();

        // The arcs of each node.
        let mut start = vec![0u32; n + 1];
        for &tail in &self.tails {
            start[tail as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut around = vec![0u32; arcs];
        for (arc, &tail) in self.tails.iter().enumerate() {
            around[fill[tail as usize] as usize] = arc as u32;
            fill[tail as usize] += 1;
        }
        drop(fill);

        let mut state = State {
            start,
            around,
            heads: std::mem::take(&mut self.heads),
            residual: std::mem::take(&mut self.capacity),
            terminal: std::mem::take(&mut self.terminal),
            tree: vec![Tree::Free; n],
            parent: vec![NONE; n],
            stamp: vec![0; n],
            distance: vec![0; n],
            active: VecDeque::new(),
            queued: vec![false; n],
            orphans: VecDeque::new(),
            time: 0,
        };
        let flow = state.run();
        self.tree = state.tree;
        flow
    }
}

struct State {
    start: Vec<u32>,
    around: Vec<u32>,
    heads: Vec<u32>,
    residual: Vec<f32>,
    terminal: Vec<f32>,
    tree: Vec<Tree>,
    /// The arc from a node to its parent, or a marker.
    parent: Vec<u32>,
    stamp: Vec<u64>,
    distance: Vec<u32>,
    active: VecDeque<u32>,
    queued: Vec<bool>,
    orphans: VecDeque<u32>,
    time: u64,
}

impl State {
    fn arcs(&self, node: usize) -> std::ops::Range<usize> {
        self.start[node] as usize..self.start[node + 1] as usize
    }

    fn set_active(&mut self, node: usize) {
        if !self.queued[node] {
            self.queued[node] = true;
            self.active.push_back(node as u32);
        }
    }

    fn run(&mut self) -> f32 {
        let n = self.terminal.len();
        for i in 0..n {
            if self.terminal[i] > 0.0 {
                self.tree[i] = Tree::Source;
                self.parent[i] = TERMINAL;
                self.distance[i] = 1;
                self.set_active(i);
            } else if self.terminal[i] < 0.0 {
                self.tree[i] = Tree::Sink;
                self.parent[i] = TERMINAL;
                self.distance[i] = 1;
                self.set_active(i);
            }
        }

        let mut flow = 0.0f32;
        let mut current: Option<usize> = None;
        loop {
            // The next active node.
            let i = match current.take().filter(|&i| self.parent[i] != NONE) {
                Some(i) => i,
                None => loop {
                    let Some(i) = self.active.pop_front() else {
                        return flow;
                    };
                    self.queued[i as usize] = false;
                    // It may have become free meanwhile.
                    if self.parent[i as usize] != NONE {
                        break i as usize;
                    }
                },
            };

            // Grow its tree until it meets the other one.
            let mut middle = NONE;
            if self.tree[i] == Tree::Source {
                for k in self.arcs(i) {
                    let a = self.around[k] as usize;
                    if self.residual[a] > 0.0 {
                        let j = self.heads[a] as usize;
                        match self.tree[j] {
                            Tree::Free => {
                                self.tree[j] = Tree::Source;
                                self.parent[j] = (a ^ 1) as u32;
                                self.stamp[j] = self.stamp[i];
                                self.distance[j] = self.distance[i] + 1;
                                self.set_active(j);
                            }
                            Tree::Sink => {
                                middle = a as u32;
                                break;
                            }
                            Tree::Source => {
                                if self.stamp[j] <= self.stamp[i]
                                    && self.distance[j] > self.distance[i]
                                {
                                    self.parent[j] = (a ^ 1) as u32;
                                    self.stamp[j] = self.stamp[i];
                                    self.distance[j] = self.distance[i] + 1;
                                }
                            }
                        }
                    }
                }
            } else {
                for k in self.arcs(i) {
                    let a = self.around[k] as usize;
                    if self.residual[a ^ 1] > 0.0 {
                        let j = self.heads[a] as usize;
                        match self.tree[j] {
                            Tree::Free => {
                                self.tree[j] = Tree::Sink;
                                self.parent[j] = (a ^ 1) as u32;
                                self.stamp[j] = self.stamp[i];
                                self.distance[j] = self.distance[i] + 1;
                                self.set_active(j);
                            }
                            Tree::Source => {
                                middle = (a ^ 1) as u32;
                                break;
                            }
                            Tree::Sink => {
                                if self.stamp[j] <= self.stamp[i]
                                    && self.distance[j] > self.distance[i]
                                {
                                    self.parent[j] = (a ^ 1) as u32;
                                    self.stamp[j] = self.stamp[i];
                                    self.distance[j] = self.distance[i] + 1;
                                }
                            }
                        }
                    }
                }
            }

            self.time += 1;
            if middle != NONE {
                // The node stays active: more paths may go through it.
                current = Some(i);
                flow += self.augment(middle as usize);
                while let Some(orphan) = self.orphans.pop_front() {
                    self.adopt(orphan as usize);
                }
            }
        }
    }

    /// Pushes the most flow along the path through arc `middle`, from the source's tree to the
    /// sink's, and turns the nodes it cuts off their parents into orphans.
    fn augment(&mut self, middle: usize) -> f32 {
        let from = self.heads[middle ^ 1] as usize;
        let to = self.heads[middle] as usize;

        let mut bottleneck = self.residual[middle];
        let mut i = from;
        loop {
            let a = self.parent[i];
            if a == TERMINAL {
                break;
            }
            bottleneck = bottleneck.min(self.residual[a as usize ^ 1]);
            i = self.heads[a as usize] as usize;
        }
        bottleneck = bottleneck.min(self.terminal[i]);
        let mut i = to;
        loop {
            let a = self.parent[i];
            if a == TERMINAL {
                break;
            }
            bottleneck = bottleneck.min(self.residual[a as usize]);
            i = self.heads[a as usize] as usize;
        }
        bottleneck = bottleneck.min(-self.terminal[i]);

        self.residual[middle ^ 1] += bottleneck;
        self.residual[middle] -= bottleneck;

        let mut i = from;
        loop {
            let a = self.parent[i];
            if a == TERMINAL {
                break;
            }
            let a = a as usize;
            self.residual[a] += bottleneck;
            self.residual[a ^ 1] -= bottleneck;
            if self.residual[a ^ 1] == 0.0 {
                self.parent[i] = ORPHAN;
                self.orphans.push_front(i as u32);
            }
            i = self.heads[a] as usize;
        }
        self.terminal[i] -= bottleneck;
        if self.terminal[i] == 0.0 {
            self.parent[i] = ORPHAN;
            self.orphans.push_front(i as u32);
        }

        let mut i = to;
        loop {
            let a = self.parent[i];
            if a == TERMINAL {
                break;
            }
            let a = a as usize;
            self.residual[a ^ 1] += bottleneck;
            self.residual[a] -= bottleneck;
            if self.residual[a] == 0.0 {
                self.parent[i] = ORPHAN;
                self.orphans.push_front(i as u32);
            }
            i = self.heads[a] as usize;
        }
        self.terminal[i] += bottleneck;
        if self.terminal[i] == 0.0 {
            self.parent[i] = ORPHAN;
            self.orphans.push_front(i as u32);
        }
        bottleneck
    }

    /// Finds a new parent for an orphan in its own tree, or frees it and its children.
    fn adopt(&mut self, i: usize) {
        let tree = self.tree[i];
        let mut best_arc = NONE;
        let mut best_distance = u32::MAX;

        for k in self.arcs(i) {
            let a0 = self.around[k] as usize;
            // The arc must carry flow from the parent to the orphan (source tree), or the other
            // way (sink tree).
            let open = match tree {
                Tree::Source => self.residual[a0 ^ 1] > 0.0,
                _ => self.residual[a0] > 0.0,
            };
            if !open {
                continue;
            }
            let mut j = self.heads[a0] as usize;
            if self.tree[j] != tree || self.parent[j] == NONE {
                continue;
            }
            // How far is j from the terminal, if its path to it is whole.
            let mut d = 0u32;
            let reaches = loop {
                if self.stamp[j] == self.time {
                    d += self.distance[j];
                    break true;
                }
                let a = self.parent[j];
                d += 1;
                if a == TERMINAL {
                    self.stamp[j] = self.time;
                    self.distance[j] = 1;
                    break true;
                }
                if a == ORPHAN || a == NONE {
                    break false;
                }
                j = self.heads[a as usize] as usize;
            };
            if reaches {
                if d < best_distance {
                    best_arc = a0 as u32;
                    best_distance = d;
                }
                // Mark the path as checked.
                let mut j = self.heads[a0] as usize;
                while self.stamp[j] != self.time {
                    self.stamp[j] = self.time;
                    self.distance[j] = d;
                    d -= 1;
                    j = self.heads[self.parent[j] as usize] as usize;
                }
            }
        }

        if best_arc != NONE {
            self.parent[i] = best_arc;
            self.stamp[i] = self.time;
            self.distance[i] = best_distance + 1;
            return;
        }

        // No parent: the node becomes free. Its neighbours in the tree that could now grow into
        // it become active; its children become orphans.
        self.tree[i] = Tree::Free;
        self.parent[i] = NONE;
        for k in self.arcs(i) {
            let a0 = self.around[k] as usize;
            let j = self.heads[a0] as usize;
            if self.tree[j] != tree || self.parent[j] == NONE {
                continue;
            }
            let open = match tree {
                Tree::Source => self.residual[a0 ^ 1] > 0.0,
                _ => self.residual[a0] > 0.0,
            };
            if open {
                self.set_active(j);
            }
            let a = self.parent[j];
            if a != TERMINAL && a != ORPHAN && self.heads[a as usize] as usize == i {
                self.parent[j] = ORPHAN;
                self.orphans.push_back(j as u32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_is_cut_at_its_weakest_edge() {
        // source -> 0 -> 1 -> 2 -> sink, with the middle edge the thinnest.
        let mut graph = MaxFlow::new(3);
        graph.add_node(0, 10.0, 0.0);
        graph.add_node(1, 0.0, 0.0);
        graph.add_node(2, 0.0, 10.0);
        graph.add_edge(0, 1, 5.0, 5.0);
        graph.add_edge(1, 2, 2.0, 2.0);
        let flow = graph.compute();
        assert_eq!(flow, 2.0);
        // Nodes 0 and 1 stay with the source, node 2 goes to the sink.
        assert!(!graph.is_sink_side(0));
        assert!(!graph.is_sink_side(1));
        assert!(graph.is_sink_side(2));
    }

    #[test]
    fn a_grid_matches_a_simple_flow_computation() {
        // Two parallel paths of capacities 3 and 4 between the terminals.
        let mut graph = MaxFlow::new(4);
        graph.add_node(0, 3.0, 0.0);
        graph.add_node(1, 4.0, 0.0);
        graph.add_node(2, 0.0, 5.0);
        graph.add_node(3, 0.0, 5.0);
        graph.add_edge(0, 2, 3.0, 0.0);
        graph.add_edge(1, 3, 4.0, 0.0);
        graph.add_edge(0, 3, 1.0, 0.0);
        assert_eq!(graph.compute(), 7.0);
    }

    /// The flow by repeated shortest augmenting paths over a dense matrix.
    fn reference(capacity: &mut [Vec<f64>], source: usize, sink: usize) -> f64 {
        let n = capacity.len();
        let mut flow = 0.0;
        loop {
            let mut before = vec![usize::MAX; n];
            before[source] = source;
            let mut queue = VecDeque::from([source]);
            while let Some(u) = queue.pop_front() {
                for v in 0..n {
                    if before[v] == usize::MAX && capacity[u][v] > 1e-9 {
                        before[v] = u;
                        queue.push_back(v);
                    }
                }
            }
            if before[sink] == usize::MAX {
                return flow;
            }
            let mut push = f64::MAX;
            let mut v = sink;
            while v != source {
                push = push.min(capacity[before[v]][v]);
                v = before[v];
            }
            let mut v = sink;
            while v != source {
                capacity[before[v]][v] -= push;
                capacity[v][before[v]] += push;
                v = before[v];
            }
            flow += push;
        }
    }

    #[test]
    fn random_graphs_have_the_flow_of_the_reference() {
        let mut seed = 12345u64;
        let mut random = move |limit: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % limit
        };
        for _ in 0..200 {
            let n = 4 + random(12) as usize;
            let (s, t) = (n, n + 1);
            let mut dense = vec![vec![0.0f64; n + 2]; n + 2];
            let mut graph = MaxFlow::new(n);
            for node in 0..n {
                let (from_source, to_sink) = (random(6) as f32, random(6) as f32);
                graph.add_node(node, from_source, to_sink);
                // The links are netted: one of them is left.
                let net = f64::from(from_source - to_sink);
                if net > 0.0 {
                    dense[s][node] = net;
                } else {
                    dense[node][t] = -net;
                }
            }
            for _ in 0..n * 2 {
                let (a, b) = (random(n as u64) as usize, random(n as u64) as usize);
                if a == b {
                    continue;
                }
                let (forward, back) = (random(5) as f32, random(5) as f32);
                graph.add_edge(a, b, forward, back);
                dense[a][b] += f64::from(forward);
                dense[b][a] += f64::from(back);
            }
            let expected = reference(&mut dense, s, t);
            let flow = f64::from(graph.compute());
            assert!((flow - expected).abs() < 1e-4, "{flow} against {expected}");
        }
    }
}
