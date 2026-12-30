use super::*;

#[test]
fn every_program_is_listed_once() {
    let mut names: Vec<_> = PROGRAMS.iter().map(|program| program.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), PROGRAMS.len());
}

#[test]
fn the_plugin_has_the_version_of_its_crate() {
    let plugin: serde_json::Value =
        serde_json::from_str(include_str!("../../plugin.json")).unwrap();
    assert_eq!(plugin["version"], env!("CARGO_PKG_VERSION"));
}

/// Upstream's are in a file: those of the commit the port follows, or of the release 3.4.0
/// where that is ahead. `baseline/versions.sh` writes it.
#[test]
fn versions_are_upstreams() {
    let upstream: std::collections::HashMap<&str, &str> =
        (include_str!("../data/upstream_versions.txt").lines())
            .map(|line| line.split_once(' ').unwrap())
            .collect();
    for program in PROGRAMS {
        let version = upstream.get(program.name);
        assert_eq!(Some(&program.version), version, "{}", program.name);
    }
}
