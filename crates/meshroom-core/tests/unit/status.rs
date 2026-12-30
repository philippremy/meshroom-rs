use super::*;

#[test]
fn chunks_of_a_node() {
    use Status::*;
    assert_eq!(whole(&[Success, Success]), Success);
    assert_eq!(whole(&[Success, None]), None);
    assert_eq!(whole(&[Running, Error, Success]), Error);
    assert_eq!(whole(&[Submitted, Running]), Running);
    assert_eq!(whole(&[Killed]), Killed);
    let missing = node_status(Path::new("/nowhere/at/all"));
    assert_eq!((missing.status, missing.chunks.len()), (None, 0));
    assert_eq!(missing.job, "NONE");
}
