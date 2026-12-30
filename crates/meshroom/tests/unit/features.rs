use super::*;

#[test]
fn values_as_lists() {
    let list = serde_json::json!(["sift", "dspsift"]);
    assert_eq!(strings(Some(list)), ["sift", "dspsift"]);
    assert_eq!(
        strings(Some(serde_json::json!("sift,akaze"))),
        ["sift", "akaze"]
    );
    assert_eq!(
        paths(Some(serde_json::json!("/a,b/c"))),
        [PathBuf::from("/a,b/c")]
    );
}
