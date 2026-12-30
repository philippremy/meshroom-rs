use super::*;

#[test]
fn fc_match_output() {
    let face = parse_fc_match("/usr/share/fonts/noto/NotoSansCJK-Regular.ttc\n2").unwrap();
    assert_eq!(
        face.path,
        Path::new("/usr/share/fonts/noto/NotoSansCJK-Regular.ttc")
    );
    assert_eq!(face.index, 2);
    assert!(parse_fc_match("").is_none());
}

#[test]
fn regular_faces_first() {
    let first = |kind| {
        let names = [
            "NotoColorEmoji.ttf",
            "LiberationSans-Bold.ttf",
            "NotoSansMono-Regular.ttf",
            "LiberationMono-Regular.ttf",
            "NotoSansAdlam-Regular.ttf",
            "NotoSans-Regular.ttf",
        ];
        names
            .into_iter()
            .min_by_key(|name| unlikeliness(Path::new(name), kind))
    };
    assert_eq!(first("sans"), Some("NotoSans-Regular.ttf"));
    assert_eq!(first("mono"), Some("NotoSansMono-Regular.ttf"));
}

#[test]
fn only_outline_fonts() {
    assert!(load(&[Face::at("/nonexistent/font.pcf.gz")]).is_none());
}
