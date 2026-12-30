use super::*;

#[test]
fn all_builtin_nodes_load() {
    assert_eq!(builtin().iter().count(), 114);
    assert_eq!(internal_inputs().len(), 6);
}
