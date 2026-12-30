use super::*;

#[test]
fn numbers_are_converted_between_types() {
    let p = Property::u32_array("a", &[1, 2, 3]);
    assert_eq!(p.f64s(0).unwrap(), vec![1.0, 2.0, 3.0]);
    assert_eq!(p.first_u32(0), Some(1));
    let s = Property::string_array("s", &["x", "yz"]);
    assert_eq!(s.strings(0).unwrap(), vec!["x", "yz"]);
    assert_eq!(half_to_f64(0x3c00), 1.0);
    assert_eq!(half_to_f64(0xc000), -2.0);
}
