//! Meshroom's installer for Windows, made with NSIS: `Meshroom.exe`,
//! `MeshroomWorker.exe`, `meshroom_batch.exe`, `meshroom_compute.exe`, and next to them `templates`, `licenses` and
//! `plugins`, as Meshroom finds them. The installer names its folder, shortcuts
//! and entry for uninstalling after the product, so a nightly build, `Meshroom
//! Nightly.exe`, has its own.

use std::fs;

use anyhow::{Context as _, Result, bail};

use crate::{COMMANDS, Context, PACKAGES, WORKER, package, packager_config, put};

pub fn bundle(context: &Context, target: &str) -> Result<()> {
    if !target.contains("windows") {
        bail!("{target} is not a Windows target");
    }
    let product = context.edition.product();
    let built = context.build(target, &PACKAGES)?;
    let stage = context.fresh("stage")?;
    let bin = stage.join("bin");
    fs::create_dir_all(&bin)?;
    put(
        &built.join("meshroom.exe"),
        &bin.join(format!("{product}.exe")),
    )?;
    put(
        &built.join("meshroom-worker.exe"),
        &bin.join(format!("{WORKER}.exe")),
    )?;
    for command in COMMANDS {
        let file = format!("{command}.exe");
        put(&built.join(&file), &bin.join(&file))?;
    }
    let resources = stage.join("resources");
    context.stage_resources(target, &resources)?;
    let plugins = resources.join("plugins");
    context.stage_plugins(target, &plugins, false)?;

    let mut binaries = vec![
        serde_json::json!({ "path": product, "main": true }),
        serde_json::json!({ "path": WORKER, "main": false }),
    ];
    binaries.extend(COMMANDS.map(|path| serde_json::json!({ "path": path, "main": false })));
    let mut nsis = serde_json::json!({
        // For every user, in Program Files by default: the installer asks for
        // administrator rights, without which it cannot write there.
        "installMode": "perMachine",
    });
    let icon = context.root.join(format!(
        "crates/meshroom/bundle/windows/{}.ico",
        context.edition.file()
    ));
    if icon.is_file() {
        nsis["installerIcon"] = serde_json::json!(icon);
    } else {
        tracing::warn!("no icon: {} is missing", icon.display());
    }
    let config = packager_config(
        context,
        target,
        serde_json::json!({
            "formats": ["nsis"],
            "binariesDir": bin,
            "binaries": binaries,
            "resources": context.resources(&resources)?,
            "nsis": nsis,
        }),
    )?;
    for made in package(&config)? {
        // It is named after the executable, but a download better has no spaces.
        let name = made.file_name().context("the installer has no name")?;
        let name = name
            .to_string_lossy()
            .replacen(product, context.edition.file(), 1);
        let installer = made.with_file_name(name);
        if installer != made {
            fs::rename(&made, &installer)?;
        }
        tracing::info!("made {}", installer.display());
    }
    Ok(())
}
