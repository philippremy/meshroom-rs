use super::*;

fn text(pairs: &Pairs) -> String {
    let mut out = Vec::new();
    write_to(&mut out, pairs).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn lists_read_back_with_the_lower_id_first() {
    let mut pairs = Pairs::new();
    parse("3 1\t2\r\n1  2\n", &mut pairs).unwrap();
    assert_eq!(pairs, Pairs::from([(1, 3), (2, 3), (1, 2)]));
    assert!(parse("7\n", &mut pairs).is_err());
    assert!(parse("7 x\n", &mut pairs).is_err());
}

#[test]
fn one_line_for_each_first_view() {
    let pairs = Pairs::from([(2, 3), (1, 3), (1, 2)]);
    assert_eq!(text(&pairs), "1 2 3\n2 3\n");
    assert_eq!(text(&Pairs::new()), "");
}
