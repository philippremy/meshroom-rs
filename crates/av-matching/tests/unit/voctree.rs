use std::fs;

use super::*;

/// Two branches and two levels: each centre has one value throughout.
fn tree() -> VocabularyTree {
    let folder = std::env::current_dir().unwrap().join("../../tmp");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("test-voctree.SIFT.tree");
    let mut data = Vec::new();
    for number in [2_u32, 2, 6] {
        data.extend(number.to_le_bytes());
    }
    // The children of the root, then of each of them; the last one is not used.
    for value in [10.0_f32, 100.0, 0.0, 20.0, 90.0, 110.0] {
        data.extend([value; DIMENSION].iter().flat_map(|v| v.to_le_bytes()));
    }
    data.extend([1, 1, 1, 1, 1, 0]);
    fs::write(&path, data).unwrap();
    let tree = VocabularyTree::load(&path).unwrap();
    fs::remove_file(&path).unwrap();
    tree
}

#[test]
fn a_descriptor_goes_to_the_nearest_child_at_each_level() {
    let tree = tree();
    assert_eq!(tree.words(), 4);
    let word = |value: u8| tree.word(&[value; DIMENSION]);
    assert_eq!([word(1), word(30), word(95)], [0, 1, 2]);
    // There is no fourth word, however near.
    assert_eq!(word(200), 2);
    // Halfway between two, the first.
    assert_eq!(word(10), 0);
    let document = tree.document(&[[1_u8; DIMENSION], [1; DIMENSION], [30; DIMENSION]]);
    assert_eq!(document, Document(vec![1]));
}

#[test]
fn images_rank_by_shared_words() {
    let documents = [
        Document(vec![0, 1, 2]),
        Document(vec![2, 3]),
        Document(vec![0, 1]),
        Document(vec![]),
    ];
    let by_view: BTreeMap<IndexT, &Document> = (10..).zip(&documents).collect();
    let database = Database::new(4, &by_view);
    assert_eq!(database.most_similar(&documents[0], 10, 0), [12, 11, 13]);
    assert_eq!(database.most_similar(&documents[0], 10, 1), [12]);
    // Equals by view.
    assert_eq!(database.most_similar(&documents[3], 13, 2), [10, 11]);
}
