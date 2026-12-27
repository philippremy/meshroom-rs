//! `Meshroom.app`: Meshroom and `alicevision` with its `aliceVision_<name>`
//! links in `Contents/MacOS`, AliceVision's data in `Contents/Resources`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail};
use apple_codesign::{
    BundleSigner, CodeSignatureFlags, SettingsScope, SigningSettings, cryptography::parse_pfx_data,
};

use crate::{Context, PRODUCT, package, packager_config, put, run};

/// The oldest macOS the bundle says it runs on.
const MINIMUM_SYSTEM: &str = "13.0";
/// Apple's time-stamp server, for signatures with a certificate.
const TIME_STAMP_URL: &str = "http://timestamp.apple.com/ts01";

pub fn bundle(context: &Context, target: &str, p12: Option<&Path>) -> Result<()> {
    if !target.contains("apple-darwin") {
        bail!("{target} is not a macOS target");
    }
    let built = context.build(target)?;
    let stage = context.fresh("stage")?;
    let bin = stage.join("bin");
    fs::create_dir_all(&bin)?;
    // Staged under the name the bundle runs.
    put(&built.join("meshroom"), &bin.join(PRODUCT))?;
    put(&built.join("alicevision"), &bin.join("alicevision"))?;
    let resources = stage.join("resources");
    context.stage_resources(target, &resources)?;

    let app = context.out.join(format!("{PRODUCT}.app"));
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    let config = packager_config(
        context,
        target,
        serde_json::json!({
            "formats": ["app"],
            "binariesDir": bin,
            "binaries": [
                { "path": PRODUCT, "main": true },
                { "path": "alicevision", "main": false },
            ],
            "resources": context.resources(&resources),
            "macos": { "minimumSystemVersion": MINIMUM_SYSTEM },
        }),
    )?;
    package(&config)?;

    // cargo-packager copies links as files: the programs Meshroom calls by
    // name are made here, as the build makes them next to `alicevision`.
    let macos = app.join("Contents/MacOS");
    for name in context.programs()? {
        link("alicevision", &macos.join(format!("aliceVision_{name}")))?;
    }
    add_icon(context, &app)?;
    remove_metadata(&app)?;
    sign(&app, p12)?;
    tracing::info!("made {}", app.display());
    Ok(())
}

#[cfg(unix)]
fn link(to: &str, at: &Path) -> Result<()> {
    std::os::unix::fs::symlink(to, at).with_context(|| format!("cannot link {}", at.display()))
}

#[cfg(not(unix))]
fn link(_: &str, _: &Path) -> Result<()> {
    bail!("a macOS bundle's links can only be made on macOS or Linux")
}

/// The icons `compile_icons` made, if there are any.
fn add_icon(context: &Context, app: &Path) -> Result<()> {
    let icons = icons_folder(&context.root);
    let (assets, icns) = (
        icons.join("Assets.car"),
        icons.join(format!("{PRODUCT}.icns")),
    );
    if !icns.is_file() {
        tracing::warn!("no icon: run `cargo bundler icons` on macOS first");
        return Ok(());
    }
    let resources = app.join("Contents/Resources");
    fs::copy(&icns, resources.join(icns.file_name().unwrap()))?;
    let plist_path = app.join("Contents/Info.plist");
    let mut info = plist::Value::from_file(&plist_path)?;
    let dictionary = info
        .as_dictionary_mut()
        .context("Info.plist is not a dictionary")?;
    dictionary.insert("CFBundleIconFile".into(), PRODUCT.into());
    if assets.is_file() {
        // macOS 26's icons, from Icon Composer; the .icns for earlier ones.
        fs::copy(&assets, resources.join("Assets.car"))?;
        dictionary.insert("CFBundleIconName".into(), PRODUCT.into());
    }
    info.to_file_xml(&plist_path)?;
    Ok(())
}

/// Finder's files, which would end up sealed in the signature.
fn remove_metadata(folder: &Path) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            remove_metadata(&path)?;
        } else if entry.file_name() == ".DS_Store" {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// Signs the bundle and the executables in it: ad hoc, or with the
/// certificate and key in a .p12 file, with the hardened runtime and a time
/// stamp, as notarisation wants.
fn sign(app: &Path, p12: Option<&Path>) -> Result<()> {
    let signer = BundleSigner::new_from_path(app)?;
    let mut settings = SigningSettings::default();
    let key;
    if let Some(p12) = p12 {
        let password = std::env::var("MESHROOM_P12_PASSWORD").unwrap_or_default();
        let data = fs::read(p12).with_context(|| format!("cannot read {}", p12.display()))?;
        let (certificate, private) = parse_pfx_data(&data, &password)?;
        key = private;
        settings.set_signing_key(&key, certificate);
        settings.chain_apple_certificates();
        settings.set_team_id_from_signing_certificate();
        settings.set_time_stamp_url(TIME_STAMP_URL)?;
        settings.set_code_signature_flags(SettingsScope::Main, CodeSignatureFlags::RUNTIME);
        tracing::info!("signing with {}", p12.display());
    } else {
        tracing::info!("signing ad hoc");
    }
    signer.write_signed_bundle(app, &settings)?;
    Ok(())
}

fn icons_folder(root: &Path) -> PathBuf {
    root.join("crates/meshroom/bundle/macos")
}

/// Compiles the Icon Composer icon into `Assets.car` and an `.icns`, once,
/// so that making a bundle needs no Xcode.
pub fn compile_icons(root: &Path) -> Result<()> {
    let source = root.join(format!("crates/meshroom/bundle/{PRODUCT}.icon"));
    if !source.is_dir() {
        bail!("no icon at {}", source.display());
    }
    let out = icons_folder(root);
    fs::create_dir_all(&out)?;
    let scratch = root.join("tmp/bundle/icons");
    fs::create_dir_all(&scratch)?;
    run(Command::new("xcrun")
        .arg("actool")
        .arg(&source)
        .arg("--compile")
        .arg(&out)
        .args([
            "--app-icon",
            PRODUCT,
            "--platform",
            "macosx",
            "--target-device",
            "mac",
        ])
        .args(["--minimum-deployment-target", MINIMUM_SYSTEM])
        .arg("--output-partial-info-plist")
        .arg(scratch.join("icon.plist"))
        .args([
            "--output-format",
            "human-readable-text",
            "--errors",
            "--warnings",
        ]))?;
    tracing::info!("made {}", out.display());
    Ok(())
}
