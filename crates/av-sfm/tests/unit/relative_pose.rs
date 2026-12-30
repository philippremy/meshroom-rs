use super::*;

#[test]
fn lists_that_follow_each_other_are_read() {
    let one =
        r#"{"reference":1,"next":2,"R":[0.0,0.0,0.0],"t":[1E0,0,0],"score":0.5,"errorMax":1E-3}"#;
    let poses = read(format!("[{one}]\n[{one},{one}]").as_bytes()).unwrap();
    assert_eq!(poses.len(), 3);
    assert_eq!(poses[0].translation, [1.0, 0.0, 0.0]);
    assert!(read(b"[{").is_err());
    assert!(read(b"").unwrap().is_empty());
}
