//! AliceVision without Meshroom, laid out as an upstream installation, to put
//! in the place of one: `bin/aliceVision_<name>`, each a link to one
//! executable, and `share/aliceVision`.

use std::{fs, path::Path};

use anyhow::{Context as _, Result};

use crate::{Context, copy_folder, plugins::executable_suffix, put};

pub fn install(context: &Context, target: &str) -> Result<()> {
    let built = context.cargo(&context.root, target, &["-p", "alicevision"])?;
    let root = context.fresh("")?;
    let bin = root.join("bin");
    fs::create_dir_all(&bin)?;
    let suffix = executable_suffix(target);
    let executable = format!("alicevision{suffix}");
    put(&built.join(&executable), &bin.join(&executable))?;
    link_programs(&bin, &executable, suffix, &context.programs()?)?;
    let share = root.join("share/aliceVision");
    let source = context.root.join("plugins/alicevision");
    context.stage_data(&source, &share)?;
    copy_folder(&source.join("licenses"), &share.join("licenses"))?;
    tracing::info!("made {}", root.display());
    Ok(())
}

/// Symbolic links, or hard links for Windows, where symbolic ones need
/// administrator rights or Developer Mode.
fn link_programs(bin: &Path, executable: &str, suffix: &str, programs: &[String]) -> Result<()> {
    for name in programs {
        let at = bin.join(format!("aliceVision_{name}{suffix}"));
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
        for suffix in ["", ".exe"] {
            let executable = format!("alicevision{suffix}");
            fs::write(bin.join(&executable), suffix).unwrap();
            link_programs(&bin, &executable, suffix, &["cameraInit".into()]).unwrap();
            let link = bin.join(format!("aliceVision_cameraInit{suffix}"));
            assert_eq!(fs::read_to_string(link).unwrap(), suffix);
        }
        fs::remove_dir_all(&bin).unwrap();
    }
}
