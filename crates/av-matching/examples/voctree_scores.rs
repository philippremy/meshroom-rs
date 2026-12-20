//! Prints how many words each pair of images shares, so that the vocabulary tree can be
//! compared with upstream's (see `baseline/compare_image_matching.py`).
//!
//! `voctree_scores <tree> <descriptors per image> <view id>=<file.sift.desc>...`

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

use av_core::IndexT;
use av_features::{Descriptors, read_descriptors};
use av_matching::voctree::{Database, VocabularyTree};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [tree, limit, files @ ..] = args.as_slice() else {
        return Err("usage: voctree_scores <tree> <descriptors per image> <view>=<file>...".into());
    };
    let tree = VocabularyTree::load(Path::new(tree))?;
    let limit = limit.parse()?;
    let mut documents = BTreeMap::new();
    for file in files {
        let (view, path) = file.split_once('=').ok_or("expected <view>=<file>")?;
        let floats = path.ends_with(".sift_float.desc");
        let document = match read_descriptors(Path::new(path), floats, limit)? {
            Descriptors::Bytes(values) => tree.document(&values),
            Descriptors::Floats(values) => tree.document(&values),
        };
        documents.insert(view.parse::<IndexT>()?, document);
    }
    let images = documents.iter().map(|(&view, d)| (view, d)).collect();
    let database = Database::new(tree.words(), &images);
    for (view, document) in &documents {
        for (other, score) in database.scores(document) {
            println!("{view} {other} {score}");
        }
    }
    Ok(())
}
