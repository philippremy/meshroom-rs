//! AliceVision without Meshroom, laid out as an upstream installation, to put
//! in the place of one: `bin/aliceVision_<name>` and, with its version as
//! upstream has it, `aliceVision_<name>-13.1`, links to one executable, and `share/aliceVision`.

use std::{fs, path::Path};

use anyhow::{Context as _, Result};

use crate::{Context, plugins::executable_suffix, put};

pub fn install(context: &Context, target: &str) -> Result<()> {
    let built = context.cargo(&context.root, target, &["-p", "alicevision"])?;
    let root = context.fresh("")?;
    let bin = root.join("bin");
    fs::create_dir_all(&bin)?;
    let suffix = executable_suffix(target);
    let executable = format!("alicevision{suffix}");
    put(&built.join(&executable), &bin.join(&executable))?;
    link_programs(&bin, &executable, target, &context.programs()?)?;
    let share = root.join("share/aliceVision");
    let source = context.root.join("plugins/alicevision");
    context.stage_data(&source, &share)?;
    let licenses = share.join("licenses");
    context.stage_licenses("AliceVision", &source, target, &[], &licenses)?;
    tracing::info!("made {}", root.display());
    Ok(())
}

/// Symbolic links, or hard links for Windows, where symbolic ones need
/// administrator rights or Developer Mode.
fn link_programs(
    bin: &Path,
    executable: &str,
    target: &str,
    programs: &[(String, String)],
) -> Result<()> {
    let suffix = executable_suffix(target);
    let mut links = Vec::new();
    for (name, version) in programs {
        links.push(format!("aliceVision_{name}{suffix}"));
        // Upstream's on Windows have the version in their properties only.
        if suffix.is_empty() {
            let version = if target.contains("apple") {
                version.replace('.', "_")
            } else {
                version.clone()
            };
            links.push(format!("aliceVision_{name}-{version}"));
        }
    }
    for link in links {
        let at = bin.join(link);
        #[cfg(unix)]
        if suffix.is_empty() {
            std::os::unix::fs::symlink(executable, &at)
                .with_context(|| format!("cannot link {}", at.display()))?;
            continue;
        }
        fs::hard_link(bin.join(executable), &at)
            .with_context(|| format!("cannot link {}", at.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
}
