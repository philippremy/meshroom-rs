//! Exact search, comparing every query with every database descriptor.
//!
//! For byte descriptors, four queries are compared with four database rows at a time, with
//! the instructions the processor offers: dot products on arm64, AVX2 on x86_64.

use rayon::prelude::*;

use super::{Element, Neighbours, Two};

/// How many queries one thread takes at a time.
const CHUNK: usize = 256;

pub struct Exact<'a, T: Element> {
    database: &'a [[T; 128]],
    norms: Vec<T::Norm>,
}

impl<'a, T: Element> Exact<'a, T> {
    pub fn new(database: &'a [[T; 128]]) -> Self {
        Self {
            database,
            norms: database.iter().map(T::norm).collect(),
        }
    }

    pub fn search(&self, queries: &[[T; 128]]) -> Vec<Option<Neighbours>> {
        T::exact(self, queries)
    }

    /// One pair of descriptors at a time.
    pub(super) fn pairwise(&self, queries: &[[T; 128]]) -> Vec<Option<Neighbours>> {
        queries
            .par_iter()
            .map(|query| {
                let norm = T::norm(query);
                let mut two = Two::NONE;
                for (i, (row, &row_norm)) in self.database.iter().zip(&self.norms).enumerate() {
                    two.add(T::distance(query, norm, row, row_norm), i as u32);
                }
                two.neighbours()
            })
            .collect()
    }
}

impl Exact<'_, u8> {
    pub(super) fn bytes(&self, queries: &[[u8; 128]]) -> Vec<Option<Neighbours>> {
        let mut found = vec![None; queries.len()];
        found
            .par_chunks_mut(CHUNK)
            .zip(queries.par_chunks(CHUNK))
            .for_each(|(out, queries)| chunk(queries, self.database, &self.norms, out));
        found
    }
}

type Tile = [[u32; 4]; 4];

/// The nearest neighbours of some queries, with the fastest tile the processor has.
fn chunk(
    queries: &[[u8; 128]],
    database: &[[u8; 128]],
    norms: &[u32],
    out: &mut [Option<Neighbours>],
) {
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("dotprod") {
        // SAFETY: the processor has the instructions.
        return unsafe { arm::search(queries, database, norms, out) };
    }
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has the instructions.
        return unsafe { x86::search(queries, database, norms, out) };
    }
    search_with(queries, database, norms, out, plain_tile);
}

/// The dot products of four queries with four rows.
#[inline(always)]
fn plain_tile(queries: &[[u8; 128]; 4], rows: &[[u8; 128]; 4]) -> Tile {
    std::array::from_fn(|x| std::array::from_fn(|y| super::dot(&queries[x], &rows[y])))
}

#[inline(always)]
fn search_with(
    queries: &[[u8; 128]],
    database: &[[u8; 128]],
    norms: &[u32],
    out: &mut [Option<Neighbours>],
    tile: impl Fn(&[[u8; 128]; 4], &[[u8; 128]; 4]) -> Tile,
) {
    let (tiles, rest) = queries.as_chunks::<4>();
    let (rows, last_rows) = database.as_chunks::<4>();
    let whole = rows.len() * 4;
    let distance =
        |query_norm: u32, row: usize, dot: u32| (query_norm + norms[row] - 2 * dot) as f32;
    for (t, queries) in tiles.iter().enumerate() {
        let query_norms = queries.map(|q| u8::norm(&q));
        let mut two = [Two::NONE; 4];
        for (r, rows) in rows.iter().enumerate() {
            let dots = tile(queries, rows);
            for ((two, &norm), dots) in two.iter_mut().zip(&query_norms).zip(dots) {
                for (y, dot) in dots.into_iter().enumerate() {
                    let row = 4 * r + y;
                    two.add(distance(norm, row, dot), row as u32);
                }
            }
        }
        for x in 0..4 {
            for (y, row) in last_rows.iter().enumerate() {
                let dot = super::dot(&queries[x], row);
                two[x].add(distance(query_norms[x], whole + y, dot), (whole + y) as u32);
            }
            out[4 * t + x] = two[x].neighbours();
        }
    }
    let done = queries.len() - rest.len();
    for (query, out) in rest.iter().zip(&mut out[done..]) {
        let norm = u8::norm(query);
        let mut two = Two::NONE;
        for (i, row) in database.iter().enumerate() {
            two.add(distance(norm, i, super::dot(query, row)), i as u32);
        }
        *out = two.neighbours();
    }
}

#[cfg(target_arch = "aarch64")]
mod arm {
    use std::arch::aarch64::*;

    use super::{Neighbours, Tile, search_with};

    #[target_feature(enable = "dotprod")]
    pub fn search(
        queries: &[[u8; 128]],
        database: &[[u8; 128]],
        norms: &[u32],
        out: &mut [Option<Neighbours>],
    ) {
        search_with(queries, database, norms, out, |q, d| tile(q, d));
    }

    #[inline]
    #[target_feature(enable = "dotprod")]
    fn tile(queries: &[[u8; 128]; 4], rows: &[[u8; 128]; 4]) -> Tile {
        let load = |v: &[u8; 128], k: usize| {
            // SAFETY: k < 8, so the 16 bytes lie within the descriptor.
            unsafe { vld1q_u8(v.as_ptr().add(16 * k)) }
        };
        let mut sums = [[vdupq_n_u32(0); 4]; 4];
        for k in 0..8 {
            let a: [uint8x16_t; 4] = std::array::from_fn(|x| load(&queries[x], k));
            let b: [uint8x16_t; 4] = std::array::from_fn(|y| load(&rows[y], k));
            for x in 0..4 {
                for y in 0..4 {
                    sums[x][y] = vdotq_u32(sums[x][y], a[x], b[y]);
                }
            }
        }
        std::array::from_fn(|x| {
            let s = &sums[x];
            let added = vpaddq_u32(vpaddq_u32(s[0], s[1]), vpaddq_u32(s[2], s[3]));
            let mut out = [0; 4];
            // SAFETY: `out` holds the four values.
            unsafe { vst1q_u32(out.as_mut_ptr(), added) };
            out
        })
    }
}

#[cfg(target_arch = "x86_64")]
mod x86 {
    use std::arch::x86_64::*;

    use super::{Neighbours, Tile, search_with};

    #[target_feature(enable = "avx2")]
    pub fn search(
        queries: &[[u8; 128]],
        database: &[[u8; 128]],
        norms: &[u32],
        out: &mut [Option<Neighbours>],
    ) {
        search_with(queries, database, norms, out, |q, d| tile(q, d));
    }

    /// Two queries at a time, as AVX2 has too few registers for four. The bytes are widened
    /// first: the instructions that multiply bytes directly take one of them as signed.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn tile(queries: &[[u8; 128]; 4], rows: &[[u8; 128]; 4]) -> Tile {
        let load = |v: &[u8; 128], k: usize| {
            // SAFETY: k < 8, so the 16 bytes lie within the descriptor.
            _mm256_cvtepu8_epi16(unsafe { _mm_loadu_si128(v.as_ptr().add(16 * k).cast()) })
        };
        let mut out = [[0; 4]; 4];
        for half in 0..2 {
            let mut sums = [[_mm256_setzero_si256(); 4]; 2];
            for k in 0..8 {
                let a = [load(&queries[2 * half], k), load(&queries[2 * half + 1], k)];
                for y in 0..4 {
                    let b = load(&rows[y], k);
                    for x in 0..2 {
                        sums[x][y] = _mm256_add_epi32(sums[x][y], _mm256_madd_epi16(a[x], b));
                    }
                }
            }
            for x in 0..2 {
                let s = &sums[x];
                let added =
                    _mm256_hadd_epi32(_mm256_hadd_epi32(s[0], s[1]), _mm256_hadd_epi32(s[2], s[3]));
                let added = _mm_add_epi32(
                    _mm256_castsi256_si128(added),
                    _mm256_extracti128_si256(added, 1),
                );
                // SAFETY: the row of `out` holds the four values.
                unsafe { _mm_storeu_si128(out[2 * half + x].as_mut_ptr().cast(), added) };
            }
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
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
}
