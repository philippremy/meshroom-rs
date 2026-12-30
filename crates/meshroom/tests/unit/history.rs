use super::*;

fn project(text: &str) -> Project {
    Project::parse(&format!(r#"{{"graph": {{"{text}": {{}}}}}}"#)).unwrap()
}

#[test]
fn undo_redo_and_saved() {
    let mut history = History::default();
    assert!(!history.modified());
    history.record("one".into(), project("A"), None);
    history.record("two".into(), project("B"), Some(7));
    // The same drag goes on: still one change.
    history.record("two".into(), project("C"), Some(7));
    assert!(history.modified());
    assert_eq!(history.undo_label(), Some("two"));

    let back = history.undo(project("D")).unwrap();
    assert!(back.nodes().contains_key("B"));
    assert_eq!(history.redo_label(), Some("two"));
    history.mark_saved();
    let again = history.redo(back).unwrap();
    assert!(again.nodes().contains_key("D"));
    assert!(history.modified());
    history.undo(again).unwrap();
    assert!(!history.modified());
    history.undo(project("B")).unwrap();
    assert!(history.modified());
    assert!(history.undo(project("A")).is_none());
}

#[test]
fn a_node_added_with_values_is_one_change() {
    let mut project = project("A");
    let context = Context::default();
    let views = serde_json::json!([{"path": "/i/a.jpg", "viewId": "5"}]);
    let add = Change::AddWith {
        node_type: "CameraInit".into(),
        position: [0, 120],
        values: vec![("viewpoints".into(), views)],
        label: "Add 1 Images".into(),
    };
    assert_eq!(add.label(), "Add 1 Images");
    let made = add.apply(&mut project, &context).unwrap();
    assert_eq!(made, ["CameraInit_1"]);
    let node = &project.nodes()["CameraInit_1"];
    assert_eq!(node["position"], serde_json::json!([0, 120]));
    // Set as the input takes it: a number.
    assert_eq!(node["inputs"]["viewpoints"][0]["viewId"], 5);

    let set = Change::SetAll {
        values: vec![(
            "CameraInit_1".into(),
            "viewpoints".into(),
            serde_json::json!([]),
        )],
        label: "Add 0 Images".into(),
    };
    assert!(set.apply(&mut project, &context).unwrap().is_empty());
    assert_eq!(
        project.nodes()["CameraInit_1"]["inputs"]["viewpoints"],
        serde_json::json!([])
    );
}
