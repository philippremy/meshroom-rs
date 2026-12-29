//! The `.flatpak`: the same files once more, to run in Flatpak's sandbox on its own runtime, which
//! has what the other packages depend on. One file to download, which Flatpak does not update.
//!
//! Nothing is built here, so neither `flatpak-builder` nor the runtime is needed, only `flatpak`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result};

use super::{Package, compress, write_text};
use crate::run;

const RUNTIME: &str = "org.freedesktop.Platform";
const SDK: &str = "org.freedesktop.Sdk";
/// Freedesktop's runtimes get updates for two years: raise it once a year.
const RUNTIME_VERSION: &str = "26.08";
/// Where Flatpak gets the runtime, for those who do not have it.
const RUNTIME_REPOSITORY: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

/// What Meshroom may do. Not among it: `--talk-name=org.freedesktop.Flatpak`, by which it could run
/// any program outside of the sandbox. `ScenePreview` needs that for Blender, and tells users how to
/// allow it (`plugins/scene-preview/src/blender.rs`).
const PERMISSIONS: [&str; 6] = [
    "--share=ipc",
    "--socket=wayland",
    "--socket=fallback-x11",
    // Vulkan.
    "--device=dri",
    // Downloads.
    "--share=network",
    // Projects name their photos by path, wherever these are.
    "--filesystem=host",
];

/// Writes the package, staged in `folder`, into `out`.
pub fn write(package: &Package, folder: &Path, out: &Path) -> Result<PathBuf> {
    let (app, repository) = (folder.join("app"), folder.join("repository"));
    let identifier = package.edition.identifier();
    let branch = if package.edition.nightly {
        "nightly"
    } else {
        "stable"
    };
    let arch = format!("--arch={}", package.arch);
    // What `flatpak build-init` does, which wants the SDK installed for it.
    fs::create_dir_all(app.join("files"))?;
    fs::create_dir_all(app.join("var"))?;
    let runtime = format!("{}/{RUNTIME_VERSION}", package.arch);
    write_text(
        &app.join("metadata"),
        &format!(
            "[Application]\nname={identifier}\nruntime={RUNTIME}/{runtime}\nsdk={SDK}/{runtime}\n"
        ),
    )?;
    // `cp`, as links have to stay links. The runtime looks in `files` as others do in `/usr`.
    run(Command::new("cp")
        .arg("--archive")
        .arg(package.root.join("usr/."))
        .arg(app.join("files")))?;
    describe(&app.join("files/share"), identifier)?;
    run(flatpak("build-finish")
        .arg(format!("--command={}", package.name()))
        .args(PERMISSIONS)
        .arg(&app))?;
    run(flatpak("build-export")
        // It checks the icons in a sandbox of its own, which containers do not allow.
        .args(["--disable-sandbox", &arch])
        .arg(format!("--subject=Meshroom {}", package.version))
        .arg(format!("--timestamp=@{}", package.seconds))
        .arg(&repository)
        .arg(&app)
        .arg(branch))?;
    let file = out.join(format!(
        "{}-{}.{}.flatpak",
        package.name(),
        package.version,
        package.arch
    ));
    run(flatpak("build-bundle")
        .arg(&arch)
        .arg(format!("--runtime-repo={RUNTIME_REPOSITORY}"))
        .arg(&repository)
        .arg(&file)
        .args([identifier, branch]))?;
    Ok(file)
}

fn flatpak(command: &str) -> Command {
    let mut flatpak = Command::new("flatpak");
    flatpak.arg(command);
    flatpak
}

/// Puts the entry for software centers and the icons where `build-bundle` takes them from, so that
/// they show them before it is installed. `flatpak-builder` does so with `appstreamcli compose`.
fn describe(share: &Path, identifier: &str) -> Result<()> {
    let entry = fs::read_to_string(share.join(format!("metainfo/{identifier}.metainfo.xml")))?;
    let list = share.join(format!("app-info/xmls/{identifier}.xml"));
    write_text(&list, &collection(&entry, identifier)?)?;
    compress(&list)?;
    for size in ["64x64", "128x128"] {
        let icon = format!("{identifier}.png");
        let folder = share.join("app-info/icons/flatpak").join(size);
        fs::create_dir_all(&folder)?;
        let from = share.join("icons/hicolor").join(size).join("apps");
        fs::copy(from.join(&icon), folder.join(&icon))?;
    }
    Ok(())
}

/// A list with the one application of this entry.
fn collection(entry: &str, identifier: &str) -> Result<String> {
    let start = entry
        .find("<component ")
        .context("metainfo.xml has no component")?;
    let icons: String = [64, 128]
        .map(|size| {
            format!(
                "<icon type=\"cached\" width=\"{size}\" height=\"{size}\">{identifier}.png</icon>\n"
            )
        })
        .concat();
    let component = entry[start..].replacen("</component>", &format!("{icons}</component>"), 1);
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <components version=\"0.16\" origin=\"flatpak\">\n{component}</components>\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_has_the_entry_and_its_icons() {
        let entry = include_str!("../../../../crates/meshroom/bundle/linux/metainfo.xml");
        let list = collection(entry, "a.b.c").unwrap();
        assert_eq!(list.matches("<?xml").count(), 1);
        assert_eq!(list.matches("a.b.c.png</icon>").count(), 2);
        assert!(list.trim_end().ends_with("</component>\n</components>"));
        assert!(collection("", "a").is_err());
    }
}
