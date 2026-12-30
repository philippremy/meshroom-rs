use super::*;

#[test]
fn ranges_cover_every_pair_once() {
    let pairs: Pairs = (0..23).map(|i| (i, i + 1)).collect();
    for blocks in [1, 4, 5, 23, 40] {
        let parts: Vec<Pairs> = (0..blocks).map(|i| range(&pairs, i, blocks)).collect();
        assert_eq!(parts.iter().map(Pairs::len).sum::<usize>(), 23, "{blocks}");
        let all: Pairs = parts.into_iter().flatten().collect();
        assert_eq!(all, pairs);
    }
    // The first parts take the remainder.
    assert_eq!(range(&pairs, 0, 5).len(), 5);
    assert_eq!(range(&pairs, 4, 5).len(), 4);
}

#[test]
fn options_parse_as_upstream_takes_them() {
    let line = "-i a.sfm -o out -f a b -p FAST_CASCADE_HASHING_L2 -g essential_matrix \
                    --guidedMatching True --geometricError 0.0 -l x y --rangeIteration 0";
    let matches = command()
        .try_get_matches_from(std::iter::once("x").chain(line.split_ascii_whitespace()))
        .unwrap();
    assert_eq!(paths(&matches, "featuresFolders").len(), 2);
    assert_eq!(paths(&matches, "imagePairsList").len(), 2);
}
