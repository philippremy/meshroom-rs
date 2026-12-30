use super::*;

fn of(texts: &[&str]) -> IndexT {
    let mut hasher = IdHasher::new();
    for text in texts {
        hasher.text(text);
    }
    hasher.finish()
}

#[test]
fn identifiers_never_change() {
    // A change here changes the identifiers of every scene.
    // XXH64 of nothing is 0xEF46DB3751D8E999.
    assert_eq!(of(&[]), 0x51D8_E999);
    let mut hasher = IdHasher::new();
    hasher.text("IMG_1024");
    hasher.integer(4032);
    hasher.number(4.89);
    assert_eq!(hasher.finish(), 421_183_429);
}

#[test]
fn fields_do_not_run_together() {
    assert_ne!(of(&["ab", "c"]), of(&["a", "bc"]));
}

#[test]
fn a_taken_identifier_is_passed_over() {
    let hasher = IdHasher::new();
    let first = hasher.finish();
    let second = hasher.finish_unused(|id| id == first);
    assert_ne!(first, second);
    assert_eq!(second, hasher.finish_unused(|id| id == first));
}
