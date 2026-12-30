use super::*;
use crate::search::exact::Exact;
use crate::search::exact::tests::random_descriptors;

#[test]
fn finds_near_copies() {
    let database = random_descriptors(3000, 1);
    // Queries that differ from a database descriptor in a few values.
    let queries: Vec<[u8; 128]> = database
        .iter()
        .step_by(10)
        .map(|d| {
            let mut q = *d;
            q.iter_mut()
                .step_by(9)
                .for_each(|v| *v = v.wrapping_add(20));
            q
        })
        .collect();
    let forest = KdForest::new(&database, Mt19937::new(7));
    let found = forest.search(&queries);
    let exact = Exact::new(&database).search(&queries);
    let right = found
        .iter()
        .zip(&exact)
        .filter(|(a, b)| a.unwrap().index == b.unwrap().index)
        .count();
    assert!(
        right * 10 >= queries.len() * 7,
        "{right} of {}",
        queries.len()
    );
}

#[test]
fn small_and_uniform_databases_work() {
    for count in [0, 1, 2, 7] {
        let database = vec![[9u8; 128]; count];
        let found = KdForest::new(&database, Mt19937::new(1)).search(&[[0u8; 128]]);
        assert_eq!(found[0].is_some(), count >= 2);
    }
}
