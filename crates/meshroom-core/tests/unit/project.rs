use super::*;

#[test]
fn links_and_labels() {
    let project = Project::parse(
        r#"{"graph": {
                "A_1": {"inputs": {}},
                "B_2": {"inputs": {"input": "{A_1.output}", "folders": ["x", "{A_1.output}"],
                                   "gone": "{C_1.output}", "group": {"a": "{A_1.input}"}},
                        "internalInputs": {"label": "  ", "flowInputs": ["{A_1.flowOutput}"]}},
                "B_3": {"internalInputs": {"label": "Mine"}}
            }}"#,
    )
    .unwrap();
    let links = project.links("B_2");
    let links: Vec<_> = links
        .iter()
        .map(|(a, s)| (a.as_str(), s.as_str()))
        .collect();
    assert_eq!(
        links,
        [
            ("input", "A_1.output"),
            ("folders[1]", "A_1.output"),
            ("group.a", "A_1.input"),
            ("flowInputs[0]", "A_1.flowOutput"),
        ]
    );
    assert_eq!(project.label("A_1"), "A");
    assert_eq!(project.label("B_2"), "B2");
    assert_eq!(project.label("B_3"), "Mine");
}

#[test]
fn cache_folder() {
    let project = |header: &str| {
        Project::parse(&format!(r#"{{"header": {header}, "graph": {{}}}}"#)).unwrap()
    };
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = here.join("p.mg");
    assert_eq!(project("{}").cache_dir(&file), here.join("MeshroomCache"));
    let explicit = |absolute: &str| {
        format!(
            r#"{{"cacheDir": {{"absoluteCacheDir": "{absolute}", "relativeCacheDir": "src"}}}}"#
        )
    };
    let tests = here.join("tests");
    let found = project(&explicit(tests.to_str().unwrap())).cache_dir(&file);
    assert_eq!(found, tests);
    let moved = project(&explicit("/nowhere/at/all")).cache_dir(&file);
    assert_eq!(moved, here.join("src"));
}
