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
