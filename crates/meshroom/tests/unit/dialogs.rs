use super::*;

#[test]
fn mg_is_added_once() {
    assert_eq!(with_mg("a/project".into()), PathBuf::from("a/project.mg"));
    assert_eq!(
        with_mg("a/project.mg".into()),
        PathBuf::from("a/project.mg")
    );
    assert_eq!(with_mg("a/v1.2".into()), PathBuf::from("a/v1.2.mg"));
}
