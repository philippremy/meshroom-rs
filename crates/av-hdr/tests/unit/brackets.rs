use super::*;

fn infos(folder: &std::path::Path, exposures: &[f32]) -> Vec<LuminanceInfo> {
    exposures
        .iter()
        .enumerate()
        .map(|(i, &exposure)| {
            let path = folder.join(format!("{i:03}.jpg"));
            std::fs::write(&path, b"").unwrap();
            LuminanceInfo {
                view_id: i as IndexT,
                path,
                exposure,
            }
        })
        .collect()
}

#[test]
fn groups_of_brackets() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-brackets");
    std::fs::create_dir_all(&folder).unwrap();
    // Three images per HDR, the middle exposure first.
    let three = infos(&folder, &[2.0, 1.0, 4.0, 2.0, 1.0, 4.0, 2.0, 1.0, 4.0]);
    let groups = estimate_groups(&three);
    assert!(groups.iter().all(|g| g.len() == 2), "{groups:?}");
    let rising = infos(&folder, &[1.0, 2.0, 4.0, 1.0, 2.0, 4.0]);
    assert_eq!(estimate_groups(&rising), vec![vec![0, 1, 2], vec![3, 4, 5]]);
    // A missing file is left out: 2 4 | 4 1 | 1 2 4, so groups of two, and
    // 2 4 at the end of the long run (which upstream misses).
    let mut missing = rising.clone();
    missing[0].path = folder.join("none.jpg");
    let groups = estimate_groups(&missing);
    assert_eq!(groups, vec![vec![1, 2], vec![3, 2], vec![4, 5]]);
    assert!(estimate_groups(&[]).is_empty());
}

#[test]
fn runs() {
    let at = |exposures: &[f32]| -> Vec<LuminanceInfo> {
        exposures
            .iter()
            .map(|&exposure| LuminanceInfo {
                view_id: 0,
                path: PathBuf::new(),
                exposure,
            })
            .collect()
    };
    let sizes =
        |e: &[f32]| -> Vec<usize> { split_monotonic(&at(e)).iter().map(Vec::len).collect() };
    assert_eq!(sizes(&[1.0, 2.0, 3.0, 1.0, 2.0, 3.0]), [3, 2, 3]);
    assert_eq!(sizes(&[1.0, 1.0, 2.0]), [1, 2]);
    // The run at the very end, which upstream misses.
    assert_eq!(find_run(&at(&[2.0, 3.0]), &at(&[1.0, 2.0, 3.0])), Some(1));
    assert_eq!(find_run(&at(&[5.0]), &at(&[1.0, 2.0])), None);
}

#[test]
fn divided_groups_are_by_exposure() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-brackets");
    std::fs::create_dir_all(&folder).unwrap();
    let images = infos(&folder, &[2.0, 1.0, 4.0, 2.0, 1.0, 4.0]);
    assert_eq!(
        divide_groups(&images, 3).unwrap(),
        vec![vec![1, 0, 2], vec![4, 3, 5]]
    );
    assert!(matches!(
        divide_groups(&images, 4),
        Err(Error::Groups(6, 4))
    ));
}

#[test]
fn the_reference_is_found_by_luminance() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tests");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("hdr_statistics.txt");
    let group = |values: [Option<f32>; 4]| -> Vec<Luminance> {
        values
            .iter()
            .enumerate()
            .map(|(i, value)| {
                let mut luminance = Luminance::unknown(i as IndexT);
                if let Some(v) = value {
                    luminance.add(i as f32 + 1.0, [*v; 3]);
                }
                luminance
            })
            .collect()
    };
    let groups = [
        group([Some(0.1), Some(0.3), Some(0.6), Some(0.9)]),
        // What is missing does not move the others.
        group([None, Some(0.3), Some(0.6), Some(0.9)]),
    ];
    write_statistics(&path, &groups).unwrap();
    assert_eq!(best_exposed(&path, 2, 4, 0.35).unwrap(), 1);
    assert_eq!(best_exposed(&path, 2, 4, 0.55).unwrap(), 2);
    assert!(matches!(
        best_exposed(&path, 1, 4, 0.5),
        Err(Error::Statistics(_))
    ));
}
