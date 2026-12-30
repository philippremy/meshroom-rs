use super::*;

#[test]
fn endpoints_are_an_address_and_a_token() {
    let endpoint = Endpoint::parse("127.0.0.1:4000/abc-1").unwrap();
    assert_eq!(endpoint.address.port(), 4000);
    assert_eq!(endpoint.token, "abc-1");
    assert_eq!(endpoint.to_string(), "127.0.0.1:4000/abc-1");
    assert_eq!(Endpoint::parse("127.0.0.1:4000"), None);
    assert_eq!(Endpoint::parse("somewhere/abc"), None);
}

#[test]
fn nothing_asked_starts_nothing() {
    assert!(start_with("p", Settings::default()).is_none());
    assert!(RUNNING.lock().unwrap().is_none());
}
