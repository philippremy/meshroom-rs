use super::*;

#[test]
fn a_license_with_a_text_is_chosen() {
    assert_eq!(chosen("Apache-2.0 OR MIT"), Some(vec!["MIT"]));
    assert_eq!(
        chosen("(Zlib OR Apache-2.0) AND BSD-3-Clause"),
        Some(vec!["Apache-2.0", "BSD-3-Clause"])
    );
    assert_eq!(chosen("MIT AND Unicode-3.0"), None);
}

#[test]
fn licenses_not_made_use_of_are_left_out() {
    let either = "Apache-2.0 OR GPL-2.0-only";
    assert!(declined(either, Path::new("LICENSE-GPLv2")));
    assert!(!declined(either, Path::new("LICENSE-APACHE")));
    assert!(!declined("LGPL-2.1", Path::new("LICENSE-LGPL")));
}

/// Of the worker, which has few crates, and of a plugin with many.
#[test]
fn packages_have_all_licenses() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("tmp/bundler-test/licenses");
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).unwrap();
    let context = Context::new(root.clone(), "licenses").unwrap();
    let target = crate::host().unwrap();
    let plugin = root.join("plugins/alicevision");
    context
        .stage_licenses("AliceVision", &plugin, &target, &[], &out)
        .unwrap();
    let read = |name: &str| fs::read_to_string(out.join(name)).unwrap();
    let copying = read("COPYING.md");
    assert!(copying.contains("| rawler | "), "{copying}");
    assert!(copying.contains("the library `rawler`"));
    // Used by the segmentation plugin alone.
    assert!(!copying.contains("| burn | "));
    for left in [
        "{product}",
        "{repository}",
        "{source}",
        "{lgpl}",
        "{libraries}",
    ] {
        assert!(!copying.contains(left), "{left}");
    }
    let texts = read("THIRD-PARTY-LICENSES.txt");
    assert!(texts.contains("GNU LESSER GENERAL PUBLIC LICENSE"));
    for original in [
        "AliceVision/COPYING.md",
        "AliceVision/LICENSE-MIT-libmv.md",
        "Meshroom/COPYING.md",
        "derived/OpenImageIO.txt",
        "derived/VLFeat.txt",
    ] {
        assert!(out.join(original).is_file(), "{original}");
    }
    fs::remove_dir_all(&out).unwrap();
}
