use super::*;

#[test]
fn relative_paths() {
    let relative = |folder, base| relative_to(Path::new(folder), Path::new(base));
    assert_eq!(relative("/a/b/features", "/a/b"), Path::new("features"));
    assert_eq!(
        relative("/a/features", "/a/b/c"),
        Path::new("../../features")
    );
    assert_eq!(relative("/a/b", "/a/b"), Path::new("."));
}

#[test]
fn duplicates_are_dropped() {
    let folders = ["x".to_owned(), "./x".to_owned(), "/n/x".to_owned()];
    assert_eq!(resolve(folders, Path::new("/n")), [PathBuf::from("/n/x")]);
}
