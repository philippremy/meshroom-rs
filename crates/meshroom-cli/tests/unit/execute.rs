use super::*;

#[test]
fn titles_and_times() {
    let mut chunk = Started {
        node: "Meshing_1".into(),
        node_type: "Meshing".into(),
        place: (1, 18),
        chunk: (0, 1),
        log: PathBuf::new(),
    };
    assert_eq!(title(&chunk), "\n[2/18] Meshing");
    chunk.chunk = (2, 3);
    assert_eq!(title(&chunk), "\n[2/18](3/3) Meshing");
    assert_eq!(duration(Duration::from_millis(1240)), "1.2 s");
    assert_eq!(duration(Duration::from_secs(61)), "1 min 1 s");
    assert_eq!(duration(Duration::from_secs(7265)), "2 h 1 min");
}
