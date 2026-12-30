use super::*;

#[test]
fn options_are_grouped_with_their_values() {
    let parsed = parse(
        r#"aliceVision_featureExtraction --input "/a b/c.sfm" --describerTypes dspsift akaze --rangeStart 0 --rangeSize 40 --maxMemory=1024 --offset -0.5"#,
    )
    .unwrap();
    assert_eq!(parsed.program, "aliceVision_featureExtraction");
    let names: Vec<_> = parsed.arguments.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "input",
            "describerTypes",
            "rangeStart",
            "rangeSize",
            "maxMemory",
            "offset"
        ]
    );
    assert_eq!(parsed.arguments[0].values, ["/a b/c.sfm"]);
    assert_eq!(parsed.arguments[1].values, ["dspsift", "akaze"]);
    assert_eq!(parsed.arguments[4].values, ["1024"]);
    assert_eq!(parsed.arguments[5].values, ["-0.5"]);
}

#[test]
fn words_before_any_option_are_kept() {
    let parsed = parse("tool first second --flag").unwrap();
    assert_eq!(parsed.arguments[0].name, "");
    assert_eq!(parsed.arguments[0].values, ["first", "second"]);
    assert!(parsed.arguments[1].values.is_empty());
    assert!(parse("").is_err());
}

#[test]
#[cfg(not(windows))]
fn the_shell_layout_quotes_what_needs_it() {
    let parsed = parse(r#"prog --input "/a b/c.sfm" --name "it's" --empty """#).unwrap();
    assert_eq!(
        multiline(&parsed),
        "prog \\\n    --input '/a b/c.sfm' \\\n    --name 'it'\\''s' \\\n    --empty ''"
    );
}
