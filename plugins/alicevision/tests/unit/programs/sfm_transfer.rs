use super::*;

#[test]
fn meshrooms_pattern_finds_the_file_name() {
    let pattern = Regex::new(r"^(?:.*\/(.*?)\.\w{3})$").unwrap();
    let found = pattern.captures("/a/b.c/img_01.jpg").unwrap();
    assert_eq!(&found[1], "img_01");
}
