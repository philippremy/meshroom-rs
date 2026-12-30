use super::*;

#[test]
fn groups_join_and_count() {
    let mut groups = DisjointSets::new(6);
    groups.join(0, 1);
    groups.join(1, 2);
    groups.join(4, 5);
    assert_eq!(groups.size(0), 3);
    assert_eq!(groups.size(2), 3);
    assert_eq!(groups.size(3), 1);
    assert_eq!(groups.size(5), 2);
}
