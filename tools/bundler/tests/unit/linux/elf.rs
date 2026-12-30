use super::*;

#[test]
fn readelf_is_read() {
    let text = "\
 0x0000000000000001 (NEEDED)             Shared library: [libgcc_s.so.1]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]

Version needs section '.gnu.version_r' contains 1 entry:
 Addr: 0x0000000000000b30  Offset: 0x00000b30  Link: 6 (.dynstr)
  000000: Version: 1  File: libc.so.6  Cnt: 2
  0x0010:   Name: GLIBC_2.4  Flags: none  Version: 9
  0x0020:   Name: GLIBC_2.34  Flags: none  Version: 8
";
    let mut found = BTreeMap::new();
    parse(text, &mut found);
    assert_eq!(found.len(), 2);
    let libc = Linked {
        library: "libc.so.6".into(),
        versions: found["libc.so.6"].clone(),
    };
    assert_eq!(libc.newest("GLIBC"), Some(vec![2, 34]));
    assert!(libc.check_glibc([2, 34]).is_ok());
    assert!(libc.check_glibc([2, 28]).is_err());
}
