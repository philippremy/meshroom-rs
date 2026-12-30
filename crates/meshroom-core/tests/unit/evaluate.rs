use super::*;

#[test]
fn paths() {
    for (path, expected) in [
        ("", ""),
        ("a//b/./c/", "a/b/c"),
        ("/a/../../b", "/b"),
        ("../a/..", ".."),
        ("//a", "//a"),
        ("a/..", "."),
        ("${X}/y", "${X}/y"),
    ] {
        assert_eq!(normal_path(path), expected, "{path}");
    }
}

// `Range.toDict` of upstream, for 45 pieces in blocks of 20, and 40 in one.
#[test]
fn chunk_ranges() {
    let names = [
        "Iteration",
        "Start",
        "End",
        "Last",
        "BlockSize",
        "EffectiveBlockSize",
        "FullSize",
        "BlocksCount",
    ];
    for (range, expected) in [
        (chunk_range(2, 20, 45, 3), [2, 40, 46, 45, 20, 6, 45, 3]),
        (chunk_range(0, 40, 40, 1), [0, 0, 40, 39, 40, 40, 40, 1]),
    ] {
        for (name, value) in names.iter().zip(expected) {
            assert_eq!(range[&format!("range{name}")], value.to_string(), "{name}");
        }
    }
}

#[test]
fn links() {
    assert_eq!(
        link_path("{CameraInit_1.output}"),
        Some("CameraInit_1.output")
    );
    assert_eq!(link_path("{\"a\": 1}"), None);
    assert_eq!(link_path("{_x}"), None);
}
