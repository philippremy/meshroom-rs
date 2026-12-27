//! Meshroom's installer for Windows, made with NSIS: everything in one
//! folder, the data next to the executables, as Meshroom finds it.

use std::{fmt::Write as _, fs, path::Path};

use anyhow::{Result, bail};

use crate::{Context, PRODUCT, package, packager_config, put};

pub fn bundle(context: &Context, target: &str) -> Result<()> {
    if !target.contains("windows") {
        bail!("{target} is not a Windows target");
    }
    let built = context.build(target)?;
    let stage = context.fresh("stage")?;
    let bin = stage.join("bin");
    fs::create_dir_all(&bin)?;
    put(
        &built.join("meshroom.exe"),
        &bin.join(format!("{PRODUCT}.exe")),
    )?;
    put(&built.join("alicevision.exe"), &bin.join("alicevision.exe"))?;
    let resources = stage.join("resources");
    context.stage_resources(target, &resources)?;

    let mut nsis = serde_json::json!({
        // For every user, in Program Files by default: the installer asks for
        // administrator rights, without which it cannot write there.
        "installMode": "perMachine",
        "preinstallSection": programs_section(&bin.join("alicevision.exe"), &context.programs()?),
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
            // alicevision.exe is installed with its programs, below.
            "binaries": [{ "path": PRODUCT, "main": true }],
            "resources": context.resources(&resources),
            "nsis": nsis,
        }),
    )?;
    for installer in package(&config)? {
        tracing::info!("made {}", installer.display());
    }
    Ok(())
}

/// NSIS sections, run before cargo-packager's: they install
/// `alicevision.exe` and make each `aliceVision_<name>.exe` a hard link to
/// it, as the build makes links next to it elsewhere. Symbolic links need
/// administrator rights or Developer Mode; hard links do not. Where the disk
/// cannot have them (FAT), it is copied. The uninstaller's section, also run
/// first, removes them.
fn programs_section(alicevision: &Path, programs: &[String]) -> String {
    let mut nsis = String::from(
        r#"!macro AliceVisionProgram NAME
  Delete "$INSTDIR\aliceVision_${NAME}.exe"
  System::Call 'kernel32::CreateHardLinkW(w "$INSTDIR\aliceVision_${NAME}.exe", w "$INSTDIR\alicevision.exe", p 0) i .r0'
  IntCmp $0 0 0 +2 +2
    CopyFiles /SILENT "$INSTDIR\alicevision.exe" "$INSTDIR\aliceVision_${NAME}.exe"
!macroend

Section AliceVisionPrograms
  SetOutPath "$INSTDIR"
"#,
    );
    let _ = writeln!(nsis, "  File \"{}\"", alicevision.display());
    for name in programs {
        let _ = writeln!(nsis, "  !insertmacro AliceVisionProgram {name}");
    }
    nsis.push_str(
        r#"SectionEnd

Section un.AliceVisionPrograms
  Delete "$INSTDIR\aliceVision_*.exe"
  Delete "$INSTDIR\alicevision.exe"
SectionEnd
"#,
    );
    nsis
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_program_is_linked() {
        let section = programs_section(Path::new("/stage/alicevision.exe"), &["cameraInit".into()]);
        assert!(section.contains("  File \"/stage/alicevision.exe\"\n"));
        assert!(section.contains("!insertmacro AliceVisionProgram cameraInit\n"));
        assert!(section.contains("Section un.AliceVisionPrograms"));
    }
}
