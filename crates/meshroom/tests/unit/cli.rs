use super::*;

#[test]
fn upstreams_flags() {
    command().debug_assert();
    let parse = |line: &str| {
        let words = std::iter::once("meshroom").chain(line.split_whitespace());
        command().try_get_matches_from(words)
    };
    let arguments = parse("a.mg -v trace -p photogrammetry").unwrap();
    assert_eq!(arguments.get_one::<String>("project").unwrap(), "a.mg");
    assert_eq!(level(&arguments), Level::TRACE);
    for line in [
        "-0",
        "-1",
        "-i a b",
        "-I a",
        "-s a.mg",
        "-o",
        "--submitLabel x",
        "--latest3",
        "--env-help",
    ] {
        let error = document(&parse(line).unwrap()).err();
        assert!(
            error.is_some_and(|e| e.contains("not supported yet")),
            "{line}"
        );
    }
    assert!(parse("-v loud").is_err());
}
