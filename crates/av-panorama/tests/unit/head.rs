use super::*;

#[test]
fn a_papywizard_file_is_read() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-papywizard");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("head.xml");
    let picture = |id: &str, bracket: u32, yaw: f64| {
        format!(
            "<pict id=\"{id}\" bracket=\"{bracket}\"><time>12:00</time>\
                 <position pitch=\"-30.5\" roll=\"0.0\" yaw=\"{yaw}\"/></pict>"
        )
    };
    let write = |pictures: &[String]| {
        let text = format!(
            "<?xml version='1.0' encoding=\"utf-8\"?>\n<!DOCTYPE papywizard>\n\
                 <papywizard version=\"c\"><header/><shoot>\n<!-- one -->{}</shoot></papywizard>",
            pictures.join("\n")
        );
        std::fs::write(&path, text).unwrap();
        read_papywizard(&path)
    };
    let shots = write(&[
        picture("10", 1, 60.0),
        picture("2", 1, 0.0),
        picture("2", 2, 0.0),
    ])
    .unwrap();
    let yaws: Vec<f64> = shots.iter().map(|s| s.yaw).collect();
    assert_eq!(yaws, [0.0, 60.0]);
    assert_eq!(shots[0].pitch, -30.5);
    assert!(write(&[picture("2", 1, 0.0), picture("2", 1, 5.0)]).is_err());
    assert!(write(&["<pict id=\"1\"/>".to_owned()]).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn rows_are_spread_over_the_sphere() {
    assert_eq!(views_per_row("2, 4,*,*,2", 20).unwrap(), [2, 4, 6, 6, 2]);
    assert_eq!(views_per_row("2 -1", 5).unwrap(), [2, 3]);
    assert_eq!(views_per_row("", 5).unwrap(), [5]);
    assert!(views_per_row("2,*,*", 5).is_err());
    assert!(views_per_row("9", 5).is_err());
    assert!(views_per_row("a", 5).is_err());

    let axis = |r: &Matrix3<f64>| r.transpose() * Vector3::z();
    let row = horizontal(5, Zenith::Last, true, 0.0);
    assert_eq!(row.len(), 5);
    assert!((axis(&row[0]) - Vector3::z()).norm() < 1e-12);
    assert!((axis(&row[1]) - Vector3::x()).norm() < 1e-12);
    // Y points down.
    assert!((axis(&row[4]) + Vector3::y()).norm() < 1e-12);
    assert_eq!(horizontal(5, Zenith::First, true, 0.0)[0], row[4]);
    assert!((axis(&horizontal(4, Zenith::None, false, 0.0)[1]) + Vector3::x()).norm() < 1e-12);

    let rows = spherical(&[1, 4], true, 0.3);
    assert_eq!(rows.len(), 5);
    assert!((axis(&rows[0]) - Vector3::y()).norm() < 1e-12);
    assert!(axis(&rows[2]).y.abs() < 1e-12);
}
