use super::*;

#[test]
fn every_type_has_its_own_code() {
    for &kind in DescriberType::ALL {
        assert_eq!(DescriberType::from_code(kind.code()), Some(kind));
    }
}
