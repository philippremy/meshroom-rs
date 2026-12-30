use super::*;

#[test]
fn distances_are_those_to_the_nearest() {
    let set = Raster::from_fn(23, 17, |x, y| (x * 7 + y * 5) % 41 == 3);
    let found = distances(&set);
    for y in 0..17i64 {
        for x in 0..23i64 {
            let nearest = (0..17 * 23)
                .filter(|&k| set.values[k])
                .map(|k| (k as i64 % 23 - x).pow(2) + (k as i64 / 23 - y).pow(2))
                .min()
                .unwrap();
            assert_eq!(found.at(x as usize, y as usize), (nearest as f32).sqrt());
        }
    }
}

/// Two images that go round the panorama, each past the other's borders, and that are
/// alike only along two columns.
fn cut(levels: usize) -> Raster<u32> {
    let (width, height) = (128, 48);
    let mut strongest = Strongest::new(width, height);
    let pieces: Vec<(i64, Raster<Rgb>, Raster<bool>)> = [(0i64, 0u32), (64, 1)]
        .into_iter()
        .map(|(left, label)| {
            let colors = Raster::from_fn(88, height, |x, _| {
                let at = (x + left as usize) % width;
                let alike = (76..80).contains(&at) || (4..8).contains(&at);
                if alike { [0.5; 3] } else { [label as f32; 3] }
            });
            let mask = Raster::filled(88, height, true);
            let weights = Raster::from_fn(88, height, |x, _| 1.0 - (x as f32 - 43.5).abs() / 44.0);
            strongest.add(label, (left as usize, 0), &weights, &mask);
            (left, colors, mask)
        })
        .collect();
    let labels = strongest.into_labels();
    assert_eq!((labels.at(74, 9), labels.at(77, 9)), (0, 1));
    let mut graph = GraphCut::new(labels, levels);
    for (left, colors, mask) in &pieces {
        graph.add((*left, 0), colors, mask);
    }
    graph.run(&Progress::new(""))
}

#[test]
fn borders_move_to_where_images_are_alike() {
    for levels in [1, 2] {
        let labels = cut(levels);
        for y in 0..48 {
            let row = labels.row(y);
            let changes: Vec<usize> = (0..128).filter(|&x| row[x] != row[(x + 1) % 128]).collect();
            let [first, second] = changes[..] else {
                panic!("{levels}: {changes:?}")
            };
            assert!((3..9).contains(&first), "{levels}: {first}");
            assert!((74..81).contains(&second), "{levels}: {second}");
            assert_eq!((row[40], row[100]), (0, 1));
        }
    }
}
