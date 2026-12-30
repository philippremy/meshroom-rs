use super::*;

#[test]
fn arguments_as_upstream() {
    command().debug_assert();
    crate::compute::command().debug_assert();
    let line = "meshroom_batch -i a b=c,d -I e -o x N=y -s p.mg --compute no --toNode M \
                    --paramOverrides A.b=1 C:d=2 --forceCompute";
    let arguments = command()
        .try_get_matches_from(line.split_whitespace())
        .unwrap();
    let inputs: Vec<&String> = arguments.get_many("input").unwrap().collect();
    assert_eq!(
        by_node(&inputs),
        BTreeMap::from([
            (String::new(), vec!["a".into()]),
            ("b".into(), vec!["c".into(), "d".into()])
        ])
    );
    assert!(!arguments.get_one::<bool>("compute").unwrap());
    let compute = |line: &str| {
        let words = std::iter::once("meshroom_compute").chain(line.split_whitespace());
        crate::compute::command().try_get_matches_from(words)
    };
    assert!(compute("p.mg --node A --iteration 2 --extern --inCurrentEnv").is_ok());
    assert!(compute("p.mg --node A -i -1").is_ok());
    assert!(compute("p.mg --iteration 2").is_err());
    assert!(compute("").is_err());
}

#[test]
fn paths_from_a_folder() {
    let relative = |a: &str, b: &str| relative(Path::new(a), Path::new(b)).replace('\\', "/");
    assert_eq!(relative("/a/b/cache", "/a/b"), "cache");
    assert_eq!(relative("/a/cache", "/a/b/c"), "../../cache");
    assert_eq!(relative("/a", "/a"), ".");
    assert_eq!(plain(Path::new("/a/b/../c/./d")), Path::new("/a/c/d"));
}

#[test]
fn output_nodes_as_upstream() {
    let project = || {
        let node = |i: usize| (format!("CopyFiles_{i}"), json!({"nodeType": "CopyFiles"}));
        let graph: serde_json::Map<String, Value> = (1..=3).map(node).collect();
        Project::from_value(json!({ "graph": graph })).unwrap()
    };
    let outputs = |values: &[&str]| -> Result<Vec<String>, String> {
        let mut project = project();
        let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        set_outputs(&mut project, &values.iter().collect::<Vec<_>>())?;
        Ok((1..=3)
            .map(|i| {
                let value = project.stored(&format!("CopyFiles_{i}"), OUTPUT).unwrap();
                value.as_str().unwrap().to_owned()
            })
            .collect())
    };
    // The last of those for all; without one, the first given to a node.
    assert_eq!(outputs(&["$A", "$B"]).unwrap(), ["$B", "$B", "$B"]);
    assert_eq!(
        outputs(&["CopyFiles_2=$A", "CopyFiles_3=$B"]).unwrap(),
        ["$A", "$A", "$B"]
    );
    assert_eq!(
        outputs(&["CopyFiles_1.output=$A", "$B"]).unwrap(),
        ["$A", "$B", "$B"]
    );
    assert_eq!(
        outputs(&["CopyFiles:output=$A"]).unwrap(),
        ["$A", "$A", "$A"]
    );
    for wrong in ["Other=$A", "Other:output=$A", "CopyFiles_1.input=$A"] {
        assert!(outputs(&[wrong]).is_err(), "{wrong}");
    }
}

#[test]
fn values_as_text() {
    let mut project = Project::from_value(json!({"graph": {
        "FeatureExtraction_1": {"nodeType": "FeatureExtraction"},
        "CopyFiles_1": {"nodeType": "CopyFiles"},
    }}))
    .unwrap();
    for text in [
        "FeatureExtraction:describerTypes=sift,akaze",
        "FeatureExtraction_1.maxThreads=4",
        "Feature.forceCpuExtraction=False",
        "CopyFiles_1.inputFiles=['/a b', '/c']",
    ] {
        set_parameter(&mut project, text).unwrap();
    }
    let stored = |node: &str, path: &str| project.stored(node, path).unwrap().clone();
    assert_eq!(
        stored("FeatureExtraction_1", "describerTypes"),
        json!(["sift", "akaze"])
    );
    assert_eq!(stored("FeatureExtraction_1", "maxThreads"), 4);
    assert_eq!(stored("FeatureExtraction_1", "forceCpuExtraction"), false);
    assert_eq!(stored("CopyFiles_1", "inputFiles"), json!(["/a b", "/c"]));
    for wrong in [
        "FeatureExtraction_1.maxThreads=many",
        "FeatureExtraction_1.none=1",
        "Meshing:x=1",
        "x",
    ] {
        assert!(set_parameter(&mut project, wrong).is_err(), "{wrong}");
    }
}
