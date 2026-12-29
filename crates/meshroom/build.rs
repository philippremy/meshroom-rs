//! On Windows, puts Meshroom's icon, `bundle/windows/Meshroom.ico` or that of
//! nightly builds, `MeshroomNightly.ico`, in the
//! executable for Explorer, shortcuts and the taskbar, and lets `main.rs`
//! give it to the window too (`cfg(meshroom_icon)`), when there is one.

use std::path::Path;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(meshroom_icon)");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=bundle");
    let file = if std::env::var_os("CARGO_FEATURE_NIGHTLY").is_some() {
        "MeshroomNightly.ico"
    } else {
        "Meshroom.ico"
    };
    let icon = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("bundle/windows")
        .join(file);
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if !windows || !icon.is_file() {
        return;
    }
    println!("cargo::rerun-if-changed={}", icon.display());
    let out = std::env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
    let script = Path::new(&out).join("meshroom.rc");
    let path = icon.display().to_string().replace('\\', "\\\\");
    std::fs::write(&script, format!("1 ICON \"{path}\"\n")).expect("cannot write meshroom.rc");
    embed_resource::compile(&script, embed_resource::NONE)
        .manifest_optional()
        .expect("cannot compile Meshroom's icon into the executable");
    println!("cargo::rustc-cfg=meshroom_icon");
}
