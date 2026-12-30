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
