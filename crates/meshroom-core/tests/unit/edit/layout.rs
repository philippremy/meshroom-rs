use super::*;

fn project() -> Project {
    Project::parse(
        r#"{"graph": {
                "A_1": {"position": [100, 50]},
                "B_1": {"position": [300, 50], "inputs": {"i": "{A_1.o}"}},
                "C_1": {"position": [500, 50], "inputs": {"i": "{A_1.o}"}},
                "D_1": {"position": [700, 50], "inputs": {"i": "{C_1.o}"}},
                "E_1": {"position": [900, 50], "inputs": {"i": "{B_1.o}", "j": "{A_1.o}"}}
            }}"#,
    )
    .unwrap()
}

fn at(places: &Places, name: &str) -> [i64; 2] {
    places.iter().find(|(n, _)| n == name).unwrap().1
}

#[test]
fn columns_follow_the_links() {
    let height = |name: &str| if name == "B_1" { 300 } else { 100 };
    let places = project().auto_layout(&[], height);
    assert_eq!(at(&places, "A_1"), [0, 0]);
    assert_eq!(at(&places, "B_1"), [200, 0]);
    assert_eq!(at(&places, "C_1"), [200, 340]);
    // D comes first in the file, but E's source is above D's.
    assert_eq!(at(&places, "E_1"), [400, 0]);
    assert_eq!(at(&places, "D_1"), [400, 140]);

    let some = project().auto_layout(&["C_1", "D_1"], height);
    assert_eq!(some, [("C_1".into(), [500, 50]), ("D_1".into(), [700, 50])]);
}

#[test]
fn a_row_becomes_a_column() {
    let places = project().align_vertically(&["B_1", "A_1", "C_1"], |_| 100);
    assert_eq!(at(&places, "B_1"), [300, 50]);
    assert_eq!(at(&places, "A_1"), [300, 190]);
    assert_eq!(at(&places, "C_1"), [300, 330]);
    assert!(project().align_horizontally(&["A_1"]).is_empty());
}
