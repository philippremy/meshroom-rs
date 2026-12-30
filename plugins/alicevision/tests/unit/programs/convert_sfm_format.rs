use super::*;

#[test]
fn wildcards() {
    let matches = |filter, path| pattern(filter).unwrap().is_match(path);
    assert!(matches("*/IMG_####.JPG", "/a/IMG_1024.JPG"));
    assert!(matches("*_@.JPG", "/a/IMG_7.JPG"));
    assert!(!matches("IMG_1024.JPG", "/a/IMG_1024.JPG"));
    assert!(pattern("(").is_none());
}
