//! Meshroom's installer for Windows, made with NSIS: `Meshroom.exe`,
//! `MeshroomWorker.exe`, and next to them `templates`, `licenses` and
//! `plugins`, as Meshroom finds them.

use std::fs;

use anyhow::{Result, bail};

use crate::{Context, PRODUCT, WORKER, package, packager_config, put};

pub fn bundle(context: &Context, target: &str) -> Result<()> {
    if !target.contains("windows") {
        bail!("{target} is not a Windows target");
    }
    let built = context.build(target, &["meshroom", "meshroom-worker"])?;
    let stage = context.fresh("stage")?;
    let bin = stage.join("bin");
    fs::create_dir_all(&bin)?;
    put(
        &built.join("meshroom.exe"),
        &bin.join(format!("{PRODUCT}.exe")),
    )?;
    put(
        &built.join("meshroom-worker.exe"),
        &bin.join(format!("{WORKER}.exe")),
    )?;
    let resources = stage.join("resources");
    context.stage_resources(&resources)?;
    let plugins = resources.join("plugins");
    context.stage_alicevision(target, &plugins, false)?;
    context.stage_plugins(target, &plugins, false)?;

    let mut nsis = serde_json::json!({
        // For every user, in Program Files by default: the installer asks for
        // administrator rights, without which it cannot write there.
        "installMode": "perMachine",
    });
    let icon = context
        .root
        .join(format!("crates/meshroom/bundle/windows/{PRODUCT}.ico"));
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
            "binaries": [
                { "path": PRODUCT, "main": true },
                { "path": WORKER, "main": false },
            ],
            "resources": context.resources(&resources)?,
            "nsis": nsis,
        }),
    )?;
    for installer in package(&config)? {
        tracing::info!("made {}", installer.display());
    }
    Ok(())
}
