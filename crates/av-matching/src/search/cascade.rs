//! Approximate search by cascade hashing (Cheng et al., "Fast and Accurate Image Matching
//! with Cascade Hashing for 3D Reconstruction", CVPR 2014), as upstream implements it.
//!
//! Descriptors are hashed by the signs of random projections. Short hashes put them into
//! buckets, long ones rank the bucket entries of a query, and only the best ranked are
//! compared in full.

use av_numeric::random::{Mt19937, Normal};
use rayon::prelude::*;

use super::{Element, Neighbours, Two};

const CODE_BITS: usize = 128;
const GROUPS: usize = 6;
const BUCKET_BITS: usize = 10;
const BUCKETS: usize = 1 << BUCKET_BITS;
/// How many of the candidates are compared in full.
const COMPARED: usize = 10;

/// The random projections.
pub struct Hasher {
    primary: Vec<[f32; 128]>,
    /// `BUCKET_BITS` rows for each group.
    secondary: Vec<[f32; 128]>,
}

/// The hashes of one image's descriptors.
pub struct Hashed {
    codes: Vec<u128>,
    bucket_ids: Vec<[u16; GROUPS]>,
    /// The descriptors in each bucket of each group.
    buckets: Vec<Vec<u32>>,
}

/// The mean of the descriptors, which hashing subtracts. Zero if there are none.
pub fn mean<T: Element>(descriptors: &[[T; 128]]) -> [f32; 128] {
    let mut sum = [0.0f32; 128];
    for descriptor in descriptors {
        for (sum, &v) in sum.iter_mut().zip(descriptor) {
            *sum += v.into();
        }
    }
    if !descriptors.is_empty() {
        sum.iter_mut().for_each(|s| *s /= descriptors.len() as f32);
    }
    sum
}

fn project(row: &[f32; 128], values: &[f32; 128]) -> f32 {
    let mut sums = [0.0f32; 8];
    for (a, b) in row.as_chunks::<8>().0.iter().zip(values.as_chunks::<8>().0) {
        for k in 0..8 {
            sums[k] += a[k] * b[k];
        }
    }
    sums.iter().sum()
}

impl Hasher {
    pub fn new(generator: &mut Mt19937) -> Self {
        let mut normal = Normal::default();
        let mut rows = |count: usize| -> Vec<[f32; 128]> {
            (0..count)
                .map(|_| std::array::from_fn(|_| normal.sample(generator) as f32))
                .collect()
        };
        Self {
            primary: rows(CODE_BITS),
            secondary: rows(GROUPS * BUCKET_BITS),
        }
    }

    pub fn hash<T: Element>(&self, descriptors: &[[T; 128]], mean: &[f32; 128]) -> Hashed {
        let (codes, bucket_ids): (Vec<u128>, Vec<[u16; GROUPS]>) = descriptors
            .par_iter()
            .map(|descriptor| {
                let values: [f32; 128] = std::array::from_fn(|k| descriptor[k].into() - mean[k]);
                let mut code = 0u128;
                for (j, row) in self.primary.iter().enumerate() {
                    code |= u128::from(project(row, &values) > 0.0) << j;
                }
                let buckets = std::array::from_fn(|group| {
                    let rows = &self.secondary[group * BUCKET_BITS..][..BUCKET_BITS];
                    rows.iter().fold(0u16, |id, row| {
                        (id << 1) | u16::from(project(row, &values) > 0.0)
                    })
                });
                (code, buckets)
            })
            .unzip();
        let mut buckets = vec![Vec::new(); GROUPS * BUCKETS];
        for (i, ids) in bucket_ids.iter().enumerate() {
            for (group, &id) in ids.iter().enumerate() {
                buckets[group * BUCKETS + usize::from(id)].push(i as u32);
            }
        }
        Hashed {
            codes,
            bucket_ids,
            buckets,
        }
    }
}

struct Scratch {
    visited: Vec<u32>,
    stamp: u32,
    /// The candidates by their Hamming distance to the query.
    ranked: Vec<Vec<u32>>,
}

/// The two nearest neighbours of each query among the candidates its hashes propose.
pub fn search<T: Element>(
    database: &[[T; 128]],
    hashed_database: &Hashed,
    queries: &[[T; 128]],
    hashed_queries: &Hashed,
) -> Vec<Option<Neighbours>> {
    let norms: Vec<T::Norm> = database.iter().map(T::norm).collect();
    let scratch = || Scratch {
        visited: vec![0; database.len()],
        stamp: 0,
        ranked: vec![Vec::new(); CODE_BITS + 1],
    };
    (0..queries.len())
        .into_par_iter()
        .with_min_len(64)
        .map_init(scratch, |scratch, q| {
            let buckets: [&Vec<u32>; GROUPS] = std::array::from_fn(|group| {
                let id = hashed_queries.bucket_ids[q][group];
                &hashed_database.buckets[group * BUCKETS + usize::from(id)]
            });
            if buckets.iter().map(|b| b.len()).sum::<usize>() <= 2 {
                return None;
            }
            scratch.stamp += 1;
            scratch.ranked.iter_mut().for_each(Vec::clear);
            let code = hashed_queries.codes[q];
            for &candidate in buckets.iter().copied().flatten() {
                let i = candidate as usize;
                if scratch.visited[i] != scratch.stamp {
                    scratch.visited[i] = scratch.stamp;
                    let distance = (code ^ hashed_database.codes[i]).count_ones();
                    scratch.ranked[distance as usize].push(candidate);
                }
            }
            let query = &queries[q];
            let norm = T::norm(query);
            // Equal distances go to the lower index, as upstream sorts them.
            let mut two = Two::NONE;
            let mut index = u32::MAX;
            for &candidate in scratch.ranked.iter().flatten().take(COMPARED) {
                let i = candidate as usize;
                let distance = T::distance(query, norm, &database[i], norms[i]);
                if distance < two.best || (distance == two.best && candidate < index) {
                    index = candidate;
                }
                two.add(distance, candidate);
            }
            two.index = index;
            two.neighbours()
        })
        .collect()
}

#[cfg(test)]
mod tests {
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
}
