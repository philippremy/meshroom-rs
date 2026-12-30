use super::*;

#[test]
fn a_list_has_the_entry_and_its_icons() {
    let entry = include_str!("../../../../../crates/meshroom/bundle/linux/metainfo.xml");
    let list = collection(entry, "a.b.c").unwrap();
    assert_eq!(list.matches("<?xml").count(), 1);
    assert_eq!(list.matches("a.b.c.png</icon>").count(), 2);
    assert!(list.trim_end().ends_with("</component>\n</components>"));
    assert!(collection("", "a").is_err());
}
