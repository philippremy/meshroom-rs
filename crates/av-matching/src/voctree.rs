//! A vocabulary tree: a descriptor's "word" is the leaf of the tree it falls into, and images
//! that share words are likely to show the same things.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use av_core::IndexT;
use rayon::prelude::*;

const DIMENSION: usize = 128;
const LANES: usize = 8;

/// Eight centres side by side, component by component, so that the distances of a descriptor
/// to all of them are computed together.
type Block = [[f32; LANES]; DIMENSION];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not a vocabulary tree of 128 value descriptors")]
    NotATree,
}

/// A trained tree of cluster centres, as AliceVision's `createVoctree` writes it.
pub struct VocabularyTree {
    branching: usize,
    levels: u32,
    /// The children of each node, those of the root first, then node by node.
    blocks: Vec<Block>,
    /// How many children each node has.
    children: Vec<usize>,
}

impl VocabularyTree {
    /// Reads the number of branches, of levels and of centres, the centres, and a byte per
    /// centre that says whether it is one.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut file = BufReader::new(file);
        let mut number = || {
            let mut bytes = [0; 4];
            file.read_exact(&mut bytes)?;
            Ok::<_, io::Error>(u32::from_le_bytes(bytes))
        };
        let (branching, levels, size) = (number()?, number()?, number()?);

        // The nodes of each level, and all above the leaves.
        let mut nodes = 0_u64;
        let mut of_level = 1_u64;
        for _ in 0..levels {
            of_level = of_level.saturating_mul(u64::from(branching));
            nodes = nodes.saturating_add(of_level);
            if nodes > u64::from(u32::MAX) {
                return Err(Error::NotATree);
            }
        }
        let expected = 12 + u64::from(size) * (4 * DIMENSION as u64 + 1);
        if levels == 0 || branching == 0 || nodes != u64::from(size) || length != expected {
            return Err(Error::NotATree);
        }

        let branching = branching as usize;
        let groups = size as usize / branching;
        let per_group = branching.div_ceil(LANES);
        let mut blocks = vec![[[0.0; LANES]; DIMENSION]; groups * per_group];
        let mut centre = [0; 4 * DIMENSION];
        for group in blocks.chunks_exact_mut(per_group) {
            for child in 0..branching {
                file.read_exact(&mut centre)?;
                let block = &mut group[child / LANES];
                for (lanes, value) in block.iter_mut().zip(centre.as_chunks::<4>().0) {
                    lanes[child % LANES] = f32::from_le_bytes(*value);
                }
            }
        }
        let mut valid = vec![0; size as usize];
        file.read_exact(&mut valid)?;
        let children = valid
            .chunks_exact(branching)
            .map(|group| group.iter().take_while(|&&v| v != 0).count())
            .collect();
        Ok(Self {
            branching,
            levels,
            blocks,
            children,
        })
    }

    /// The number of words.
    pub fn words(&self) -> usize {
        self.branching.pow(self.levels)
    }

    /// The word of a descriptor: at each level the nearest child, of equals the first.
    pub fn word<T: Copy + Into<f64>>(&self, descriptor: &[T; DIMENSION]) -> u32 {
        let descriptor: [f64; DIMENSION] = descriptor.map(Into::into);
        let per_group = self.branching.div_ceil(LANES);
        let mut node = 0;
        let mut centre = 0;
        for _ in 0..self.levels {
            let blocks = &self.blocks[node * per_group..][..per_group];
            let mut nearest = (f64::MAX, 0);
            for (b, block) in blocks.iter().enumerate() {
                let mut distances = [0.0_f64; LANES];
                for (&value, lanes) in descriptor.iter().zip(block) {
                    for (distance, &component) in distances.iter_mut().zip(lanes) {
                        let difference = value - f64::from(component);
                        *distance += difference * difference;
                    }
                }
                let count = self.children[node].saturating_sub(b * LANES);
                for (lane, &distance) in distances.iter().enumerate().take(count) {
                    if distance < nearest.0 {
                        nearest = (distance, b * LANES + lane);
                    }
                }
            }
            centre = node * self.branching + nearest.1;
            node = centre + 1;
        }
        let above_leaves = self.children.len() * self.branching - self.words();
        (centre - above_leaves) as u32
    }

    pub fn document<T: Copy + Into<f64> + Sync>(&self, descriptors: &[[T; DIMENSION]]) -> Document {
        let mut words: Vec<u32> = descriptors.par_iter().map(|d| self.word(d)).collect();
        words.sort_unstable();
        Document(
            words
                .chunk_by(|a, b| a == b)
                .filter(|run| run.len() == 1)
                .map(|run| run[0])
                .collect(),
        )
    }
}

/// The words that occur once among an image's descriptors, in order. Only these count when
/// images are compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document(Vec<u32>);

/// The images to search, filed by word.
pub struct Database {
    views: Vec<IndexT>,
    /// For each word, the images that have it, by their place in `views`.
    with_word: Vec<Vec<u32>>,
}

impl Database {
    pub fn new(words: usize, documents: &BTreeMap<IndexT, &Document>) -> Self {
        let mut with_word = vec![Vec::new(); words];
        for (place, document) in (0..).zip(documents.values()) {
            for &word in &document.0 {
                with_word[word as usize].push(place);
            }
        }
        Self {
            views: documents.keys().copied().collect(),
            with_word,
        }
    }

    /// How many words the query shares with each image, by view.
    pub fn scores(&self, query: &Document) -> Vec<(IndexT, u32)> {
        let mut scores: Vec<(IndexT, u32)> = self.views.iter().map(|&view| (view, 0)).collect();
        for &word in &query.0 {
            for &place in &self.with_word[word as usize] {
                scores[place as usize].1 += 1;
            }
        }
        scores
    }

    /// The `count` images that share most words with the query, or all of them for 0, without
    /// `except`. Of images that share as many, the one with the lower view id comes first.
    pub fn most_similar(&self, query: &Document, except: IndexT, count: usize) -> Vec<IndexT> {
        let mut scores = self.scores(query);
        scores.retain(|&(view, _)| view != except);
        let best = |&(view, score): &(IndexT, u32)| (std::cmp::Reverse(score), view);
        if count != 0 && count < scores.len() {
            scores.select_nth_unstable_by_key(count, best);
            scores.truncate(count);
        }
        scores.sort_unstable_by_key(best);
        scores.into_iter().map(|(view, _)| view).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/voctree.rs"]
mod tests;
