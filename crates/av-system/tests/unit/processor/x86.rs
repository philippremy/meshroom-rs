#[test]
fn this_processor_and_the_text() {
    // It runs these tests, which are compiled for it.
    assert!(super::has_v3());
    assert!(super::LINE.is_ascii());
}
