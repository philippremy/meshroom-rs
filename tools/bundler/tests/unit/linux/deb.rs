use super::*;
use crate::linux::elf::Linked;

#[test]
fn dependencies_come_from_the_programs() {
    let linked = |library: &str, versions: &[&str]| Linked {
        library: library.into(),
        versions: versions.iter().map(|v| (*v).to_owned()).collect(),
    };
    let mut package = Package {
        root: PathBuf::new(),
        edition: crate::edition::Edition { nightly: true },
        linked: vec![
            linked("ld-linux-x86-64.so.2", &["GLIBC_2.3"]),
            linked("libc.so.6", &["GLIBC_2.9", "GLIBC_2.34"]),
            linked("libcrypto.so.3", &["OPENSSL_3.0.0"]),
            linked("libssl.so.3", &["OPENSSL_3.0.0"]),
        ],
        version: "1~develop".into(),
        seconds: 0,
        maintainer: "A <a@b>",
        arch: "x86_64".into(),
    };
    let text = control(&package, "1~develop-1", "amd64", 5).unwrap();
    let depends = text.lines().find(|l| l.starts_with("Depends: ")).unwrap();
    assert!(text.starts_with("Package: meshroom-nightly\n"));
    assert!(depends.contains("libc6 (>= 2.34)"));
    assert_eq!(depends.matches("libssl3t64 | libssl3").count(), 1);
    assert!(depends.contains("libvulkan1"));
    assert!(text.contains("\n .\n"));
    assert!(
        text.lines()
            .skip_while(|l| !l.starts_with("Desc"))
            .all(|l| l.len() <= 80)
    );
    // Nothing is left out in silence.
    package.linked.push(linked("libfoo.so.1", &[]));
    assert!(control(&package, "1", "amd64", 5).is_err());
}
