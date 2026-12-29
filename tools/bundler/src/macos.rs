//! `Meshroom.app`: Meshroom in `Contents/MacOS` with its data in
//! `Contents/Resources`, the worker that runs plugins' programs in
//! `Contents/Helpers`, and the plugins, AliceVision among them, each in a
//! loadable bundle in `Contents/PlugIns`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail};
use apple_codesign::{
    BundleSigner, CodeSignatureFlags, SettingsScope, SigningSettings, cryptography::parse_pfx_data,
};

use crate::{
    COMMANDS, Context, PACKAGES, WORKER, edition::Edition, package, packager_config, put, run,
};

/// The oldest macOS the bundle says it runs on.
pub const MINIMUM_SYSTEM: &str = "13.0";
/// Apple's time-stamp server, for signatures with a certificate.
const TIME_STAMP_URL: &str = "http://timestamp.apple.com/ts01";
/// What the worker may do under the hardened runtime: load libraries that
/// others signed, or nobody, as those of plugins that users install. Meshroom
/// itself may not, and loads none.
const WORKER_ENTITLEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>com.apple.security.cs.disable-library-validation</key>
	<true/>
</dict>
</plist>
"#;

pub fn bundle(context: &Context, target: &str, p12: Option<&Path>) -> Result<()> {
    if !target.contains("apple-darwin") {
        bail!("{target} is not a macOS target");
    }
    let built = context.build(target, &PACKAGES)?;
    let stage = context.fresh("stage")?;
    let bin = stage.join("bin");
    fs::create_dir_all(&bin)?;
    // Staged under the name the bundle runs.
    let name = context.edition.file();
    put(&built.join("meshroom"), &bin.join(name))?;
    let resources = stage.join("resources");
    context.stage_resources(target, &resources)?;

    let app = context
        .out
        .join(format!("{}.app", context.edition.product()));
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    let config = packager_config(
        context,
        target,
        serde_json::json!({
            "formats": ["app"],
            "binariesDir": bin,
            "binaries": [{ "path": name, "main": true }],
            "resources": context.resources(&resources)?,
            "macos": { "minimumSystemVersion": MINIMUM_SYSTEM },
        }),
    )?;
    package(&config)?;

    let contents = app.join("Contents");
    let helpers = contents.join("Helpers");
    fs::create_dir_all(&helpers)?;
    put(&built.join("meshroom-worker"), &helpers.join(WORKER))?;
    for command in COMMANDS {
        put(&built.join(command), &contents.join("MacOS").join(command))?;
    }
    let plugins = contents.join("PlugIns");
    context.stage_plugins(target, &plugins, true)?;
    add_revision(context, &app)?;
    add_icon(context, &app)?;
    remove_metadata(&app)?;
    sign(&app, context.edition.identifier(), p12)?;
    tracing::info!("made {}", app.display());
    Ok(())
}

/// Gives the commit as the build's version, which the About window has in
/// brackets after Meshroom's own; the packager's is the time. Apple documents
/// both as numbers only, which its App Store insists on and macOS does not: of
/// several copies it opens the one whose number, before any text, is highest.
fn add_revision(context: &Context, app: &Path) -> Result<()> {
    let Some(revision) = context.revision() else {
        tracing::warn!("no commit found: the build's version is the time");
        return Ok(());
    };
    let path = app.join("Contents/Info.plist");
    let mut info = plist::Value::from_file(&path)?;
    info.as_dictionary_mut()
        .context("Info.plist is not a dictionary")?
        .insert("CFBundleVersion".into(), revision.into());
    info.to_file_xml(&path)?;
    Ok(())
}

/// The icons `compile_icons` made, if there are any.
fn add_icon(context: &Context, app: &Path) -> Result<()> {
    let name = context.edition.file();
    let icons = icons_folder(&context.root, context.edition);
    let (assets, icns) = (icons.join("Assets.car"), icons.join(format!("{name}.icns")));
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
    dictionary.insert("CFBundleIconFile".into(), name.into());
    if assets.is_file() {
        // macOS 26's icons, from Icon Composer; the .icns for earlier ones.
        fs::copy(&assets, resources.join("Assets.car"))?;
        dictionary.insert("CFBundleIconName".into(), name.into());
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
fn sign(app: &Path, identifier: &str, p12: Option<&Path>) -> Result<()> {
    let mut signer = BundleSigner::new_from_path(app)?;
    signer.collect_nested_bundles()?;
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
        // Not inherited by what is in the bundle, so each is named.
        settings.set_code_signature_flags(SettingsScope::Main, CodeSignatureFlags::RUNTIME);
        for path in nested_code(app)? {
            let scope = SettingsScope::Path(path);
            settings.set_code_signature_flags(scope, CodeSignatureFlags::RUNTIME);
        }
        tracing::info!("signing with {}", p12.display());
    } else {
        tracing::info!("signing ad hoc");
    }
    let worker = SettingsScope::Path(format!("Contents/Helpers/{WORKER}"));
    settings.set_binary_identifier(worker.clone(), format!("{identifier}.{WORKER}"));
    settings.set_entitlements_xml(worker, WORKER_ENTITLEMENTS)?;
    for command in COMMANDS {
        let scope = SettingsScope::Path(format!("Contents/MacOS/{command}"));
        settings.set_binary_identifier(scope, format!("{identifier}.{command}"));
    }
    signer.write_signed_bundle(app, &settings)?;
    Ok(())
}

/// The worker, the commands, the plugins' bundles, and the libraries and executables in
/// those, by their paths in the bundle.
fn nested_code(app: &Path) -> Result<Vec<String>> {
    let mut paths = vec![format!("Contents/Helpers/{WORKER}")];
    paths.extend(COMMANDS.map(|command| format!("Contents/MacOS/{command}")));
    for entry in fs::read_dir(app.join("Contents/PlugIns"))? {
        let plugin = format!("Contents/PlugIns/{}", entry?.file_name().display());
        for entry in fs::read_dir(app.join(&plugin).join("Contents/MacOS"))? {
            let file = entry?.file_name();
            paths.push(format!("{plugin}/Contents/MacOS/{}", file.display()));
        }
        paths.push(plugin);
    }
    Ok(paths)
}

fn icons_folder(root: &Path, edition: Edition) -> PathBuf {
    root.join("crates/meshroom/bundle")
        .join(edition.icons("macos"))
}

/// Compiles the Icon Composer icon into `Assets.car` and an `.icns`, once,
/// so that making a bundle needs no Xcode.
pub fn compile_icons(root: &Path, edition: Edition) -> Result<()> {
    let name = edition.file();
    let source = root.join(format!("crates/meshroom/bundle/{name}.icon"));
    if !source.is_dir() {
        bail!("no icon at {}", source.display());
    }
    let out = icons_folder(root, edition);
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
            name,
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
