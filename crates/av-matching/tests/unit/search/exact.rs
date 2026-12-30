use av_numeric::random::Mt19937;

use super::*;

pub(crate) fn random_descriptors(count: usize, seed: u32) -> Vec<[u8; 128]> {
    let mut random = Mt19937::new(seed);
    (0..count)
        .map(|_| std::array::from_fn(|_| random.uniform(255) as u8))
        .collect()
}

#[test]
fn finds_the_two_nearest() {
    // Sizes that are no multiple of the tile, and the largest possible values.
    let mut database = random_descriptors(1003, 1);
    database.push([255; 128]);
    database.push([0; 128]);
    let mut queries = random_descriptors(519, 2);
    queries[0] = [255; 128];
    queries[1] = [0; 128];
    let found = Exact::new(&database).search(&queries);
    for (query, found) in queries.iter().zip(found) {
        let mut all: Vec<(u32, usize)> = database
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let d = query
                    .iter()
                    .zip(row)
                    .map(|(&a, &b)| u32::from(a.abs_diff(b)).pow(2))
                    .sum();
                (d, i)
            })
            .collect();
        all.sort_unstable();
        let found = found.unwrap();
        assert_eq!(found.best, all[0].0 as f32);
        assert_eq!(found.second, all[1].0 as f32);
        assert_eq!(found.index as usize, all[0].1);
    }
}

#[test]
fn floats_give_the_same_neighbours() {
    let database = random_descriptors(300, 3);
    let queries = random_descriptors(50, 4);
    let floats =
        |v: &[[u8; 128]]| -> Vec<[f32; 128]> { v.iter().map(|d| d.map(f32::from)).collect() };
    let (database_f, queries_f) = (floats(&database), floats(&queries));
    assert_eq!(
        Exact::new(&database).search(&queries),
        Exact::new(&database_f).search(&queries_f)
    );
}

#[test]
fn one_descriptor_has_no_second_nearest() {
    let database = random_descriptors(1, 5);
    let queries = random_descriptors(9, 6);
    assert!(
        Exact::new(&database)
            .search(&queries)
            .iter()
            .all(Option::is_none)
    );
}
