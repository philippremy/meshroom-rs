use super::*;

#[test]
fn extra_arguments_given_twice_or_unreadable_are_told() {
    let registry = meshroom_core::registry();
    let context = meshroom_core::Context::default();
    let mut project = meshroom_core::Project::parse(r#"{"header": {}, "graph": {}}"#).unwrap();
    let name = project.add_node(registry.get("ConvertSfMFormat").unwrap(), [0, 0]);
    let problems = |project: &meshroom_core::Project| {
        let evaluation = meshroom_core::evaluate::evaluate(project, registry, &context);
        let node = evaluation
            .into_iter()
            .find(|(n, _)| *n == name)
            .unwrap()
            .1
            .unwrap();
        extra_problems(&node)
    };
    project.set_extra_arguments(&name, "--newOption 1").unwrap();
    assert!(problems(&project).is_empty());
    project
        .set_extra_arguments(&name, "--verboseLevel=trace --newOption 1")
        .unwrap();
    let told = problems(&project);
    assert_eq!(told.len(), 1);
    assert!(
        told[0].starts_with("--verboseLevel is given already"),
        "{told:?}"
    );
    project
        .set_extra_arguments(&name, r#"--note "open"#)
        .unwrap();
    assert!(problems(&project)[0].starts_with("Cannot be read"));
}
