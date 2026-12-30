use super::*;
use crate::search::exact::tests::random_descriptors;

#[test]
fn copies_find_their_originals() {
    let database = random_descriptors(2000, 1);
    let queries: Vec<[u8; 128]> = database.iter().step_by(7).copied().collect();
    let hasher = Hasher::new(&mut Mt19937::new(Mt19937::DEFAULT_SEED));
    let mean = mean(&database);
    let found = search(
        &database,
        &hasher.hash(&database, &mean),
        &queries,
        &hasher.hash(&queries, &mean),
    );
    for (q, found) in found.iter().enumerate() {
        let found = found.unwrap();
        assert_eq!((found.index as usize, found.best), (q * 7, 0.0));
    }
}
