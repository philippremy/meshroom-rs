use super::*;

#[test]
fn libraries_are_named_as_the_system_does() {
    let names = [
        "aarch64-apple-darwin",
        "x86_64-pc-windows-msvc",
        "x86_64-unknown-linux-gnu",
    ]
    .map(|target| library_file(target, "Mine"));
    assert_eq!(names, ["libMine.dylib", "Mine.dll", "libMine.so"]);
}

#[test]
fn libraries_do_not_name_the_building_machine() {
    let mac = |version| {
        let code = Path::new("Mine.bundle/Contents/MacOS/Mine");
        identity("aarch64-apple-darwin", code, version).unwrap()
    };
    assert_eq!(
        mac("3.4.0-develop"),
        [
            "link-arg=-Wl,-install_name,@rpath/Mine.bundle/Contents/MacOS/Mine",
            "link-arg=-Wl,-current_version,3.4.0",
            "link-arg=-Wl,-compatibility_version,3",
        ]
    );
    assert!(mac("0.2.1")[2].ends_with(",0.2"));
    let linux = identity(
        "x86_64-unknown-linux-gnu",
        Path::new("Mine/bin/libMine.so"),
        "1.0",
    );
    assert_eq!(linux.unwrap(), ["link-arg=-Wl,-soname,libMine.so"]);
}

#[test]
fn plugins_go_where_meshroom_finds_them() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/bundler-test/place");
    let folder = Place::new(&out, "Mine", false).unwrap();
    assert_eq!(folder.data, out.join("Mine"));
    assert_eq!(folder.code, out.join("Mine/bin"));
    let bundle = Place::new(&out, "Mine", true).unwrap();
    assert_eq!(bundle.data, out.join("Mine.bundle/Contents/Resources"));
    assert_eq!(bundle.code, out.join("Mine.bundle/Contents/MacOS"));
    fs::remove_dir_all(&out).unwrap();

    let information = information("a.b", "Mine", "1.0-develop", Some("Mine"));
    let entry = |key: &str| information.as_dictionary()?.get(key)?.as_string();
    assert_eq!(entry("CFBundlePackageType"), Some("BNDL"));
    assert_eq!(entry("CFBundleExecutable"), Some("Mine"));
    assert_eq!(entry("CFBundleShortVersionString"), Some("1.0-develop"));
    assert_eq!(entry("CFBundleVersion"), Some("1.0"));
    assert!(entry("CFBundleIdentifier").unwrap().ends_with(".Mine"));
}
