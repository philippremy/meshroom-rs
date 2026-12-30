use super::*;

#[test]
fn versions_are_ordered() {
    assert_eq!(
        version("2026.1.0-develop", Some("139-4534ad9-dirty")),
        "2026.1.0~develop139.4534ad9.dirty"
    );
    assert_eq!(version("2026.1.0", Some("139-4534ad9")), "2026.1.0");
    assert_eq!(version("2026.1.0-develop", None), "2026.1.0~develop");
}
