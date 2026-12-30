use super::*;

#[test]
fn each_program_is_linked() {
    let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/bundler-test/links");
    let _ = fs::remove_dir_all(&bin);
    fs::create_dir_all(&bin).unwrap();
    for (target, links) in [
        (
            "aarch64-apple-darwin",
            &["aliceVision_cameraInit", "aliceVision_cameraInit-13_1"][..],
        ),
        (
            "x86_64-unknown-linux-gnu",
            &["aliceVision_meshing", "aliceVision_meshing-13.1"],
        ),
        ("x86_64-pc-windows-msvc", &["aliceVision_cameraInit.exe"]),
    ] {
        let suffix = executable_suffix(target);
        let name = if target.contains("linux") {
            "meshing"
        } else {
            "cameraInit"
        };
        let executable = format!("alicevision{suffix}");
        fs::write(bin.join(&executable), suffix).unwrap();
        link_programs(&bin, &executable, target, &[(name.into(), "13.1".into())]).unwrap();
        for link in links {
            assert_eq!(fs::read_to_string(bin.join(link)).unwrap(), suffix);
        }
    }
    fs::remove_dir_all(&bin).unwrap();
}
