use super::*;

fn template(key: &str, category: &str) -> Template {
    Template {
        name: default_label(key),
        key: key.into(),
        path: PathBuf::from(format!("{key}.mgt")),
        label: default_label(key),
        category: category.into(),
        color: category_color(category),
        icon: String::new(),
        description: String::new(),
    }
}

#[test]
fn labels_from_keys() {
    assert_eq!(default_label("panoramaHdr"), "Panorama Hdr");
    assert_eq!(default_label("photogrammetry"), "Photogrammetry");
    assert_eq!(
        default_label("cameraTrackingLidarWithMeshResection"),
        "Camera Tracking Lidar With Mesh Resection"
    );
    assert_eq!(default_label("hdr2Fusion"), "Hdr2 Fusion");
    assert_eq!(default_label(""), "");
}

/// Values from upstream's `hashedCategoryColor` and `categoryColor`.
#[test]
fn colors_as_upstream() {
    assert_eq!(crc32(b"segmentation"), 0x0bc2_a2f5);
    assert_eq!(
        category_color("camera tracking "),
        Color32::from_rgb(0x5b, 0x7b, 0xf0)
    );
    assert_eq!(category_color(""), UNCATEGORIZED);
    assert_eq!(category_color("other"), UNCATEGORIZED);
    assert_eq!(category_color("Mine"), Color32::from_rgb(0x5f, 0x9c, 0xdd));
    assert_eq!(
        category_color("Robots"),
        Color32::from_rgb(0xdd, 0x5f, 0xab)
    );
}

#[test]
fn grouped_as_upstream() {
    let templates = [
        template("zeta", "Zoo"),
        template("alpha", ""),
        template("panoramaHdr", "hdr & panorama"),
        template("beta", "apes"),
        template("photogrammetry", "3D Reconstruction"),
    ];
    let builtin: Vec<&str> = CATEGORY_COLORS.iter().map(|(n, _)| *n).collect();
    let groups = group_by_category(&templates, &builtin);
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "3D Reconstruction",
            "HDR & Panorama",
            "apes",
            "Zoo",
            "Other"
        ]
    );
}

/// Cases checked against upstream's `layoutCategories`.
#[test]
fn laid_out_as_upstream() {
    let group = |name: &str, count: usize| Group {
        name: name.into(),
        color: UNCATEGORIZED,
        templates: (0..count)
            .map(|i| template(&format!("t{i}"), name))
            .collect(),
    };
    let groups = [group("A", 14), group("B", 3), group("C", 7), group("D", 1)];
    type Summary = Vec<Vec<(String, usize, usize, usize, bool)>>;
    let summary = |rows: Vec<Vec<Block>>| -> Summary {
        rows.into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|b| (b.name, b.span, b.rows, b.templates.len(), b.truncated))
                    .collect()
            })
            .collect()
    };
    let s = |n: &str, span, rows, shown, truncated| (n.to_owned(), span, rows, shown, truncated);
    assert_eq!(
        summary(layout(&groups, 4, &[])),
        vec![
            vec![s("A", 3, 5, 14, false), s("B", 1, 3, 3, false)],
            vec![s("C", 3, 3, 7, false), s("D", 1, 1, 1, false)],
        ]
    );
    assert_eq!(
        summary(layout(&groups, 1, &[])),
        vec![
            vec![s("A", 1, 6, 5, true)],
            vec![s("B", 1, 3, 3, false)],
            vec![s("C", 1, 6, 5, true)],
            vec![s("D", 1, 1, 1, false)],
        ]
    );
    assert_eq!(
        summary(layout(&groups, 3, &["a".into()])),
        vec![vec![s("A", 3, 5, 14, false)]]
    );
}
