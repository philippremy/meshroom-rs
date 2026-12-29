//! Meshroom for Linux: a `.deb`, an `.rpm`, a `.flatpak` and a `.tar.gz`, all with the same files.
//!
//! `usr/lib/meshroom` has Meshroom, its worker, `templates` and `plugins`, as Meshroom finds
//! them, and `usr/bin/meshroom` is a link to it. The rest is what desktops read: the launcher,
//! icons, the type of project files and the entry for software centers. Distributions update
//! their caches of those by themselves (triggers), so the packages run no scripts.
//!
//! What the programs are linked with is read from them (`elf.rs`), and what they load while they
//! run is listed here.

mod deb;
mod elf;
mod flatpak;
mod rpm;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail, ensure};

use crate::{COMMANDS, Context, PACKAGES, WORKER, edition::Edition, put, run};
use elf::Linked;

const SUMMARY: &str = "Reconstruct 3D models from photos";
const DESCRIPTION: &str = "\
Meshroom turns photos of an object or a place into a textured 3D model. It also tracks cameras in \
films, stitches panoramas, merges exposures to HDR images and calibrates colors.\n\
\n\
This is a port of AliceVision's Meshroom to Rust, with AliceVision, image segmentation, \
depth estimation and the preview of scenes built in. Computing depth needs a graphics card with Vulkan.";
const HOMEPAGE: &str = "https://github.com/philippremy/meshroom-rs";
/// GitHub's address that takes no mail.
pub const MAINTAINER: &str = "Philipp Remy <philippremy@users.noreply.github.com>";

/// The newest glibc the packages may need: that of Enterprise Linux 9, on which they are built.
/// Ubuntu 22.04 has 2.35, Debian 12 has 2.36.
const NEWEST_GLIBC: [u32; 2] = [2, 34];

/// Libraries that are loaded while Meshroom runs, which nothing in the files tells, and the
/// packages that have them in Debian and Ubuntu. Without these there is no window. X11's are for
/// those who do not use Wayland, and the other way round.
const LOADED: [(&str, &str); 10] = [
    ("libvulkan.so.1", "libvulkan1"),
    ("libwayland-client.so.0", "libwayland-client0"),
    ("libxkbcommon.so.0", "libxkbcommon0"),
    ("libxkbcommon-x11.so.0", "libxkbcommon-x11-0"),
    ("libX11.so.6", "libx11-6"),
    ("libX11-xcb.so.1", "libx11-xcb1"),
    ("libxcb.so.1", "libxcb1"),
    ("libXcursor.so.1", "libxcursor1"),
    ("libXi.so.6", "libxi6"),
    ("libXrender.so.1", "libxrender1"),
];

/// A package of Meshroom, and what it says about itself.
struct Package<'a> {
    /// The folder with `usr`.
    root: PathBuf,
    edition: Edition,
    linked: Vec<Linked>,
    /// As both kinds of packages order versions: what follows `~` comes before what does not.
    version: String,
    /// The time of the commit, for all files, so that a commit always gives the same packages.
    seconds: i64,
    maintainer: &'a str,
    /// `x86_64` or `aarch64`.
    arch: String,
}

impl Package<'_> {
    /// What it and the command are called.
    fn name(&self) -> &'static str {
        self.edition.command()
    }

    /// What it is, in a line.
    fn summary(&self) -> String {
        let kind = if self.edition.nightly {
            " (nightly build)"
        } else {
            ""
        };
        format!("{SUMMARY}{kind}")
    }
}

/// Breaks the paragraphs of a text into lines of at most this many characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.lines() {
        lines.push(String::new());
        for word in paragraph.split(' ').filter(|w| !w.is_empty()) {
            match lines.last_mut() {
                Some(line) if line.is_empty() => line.push_str(word),
                Some(line) if line.len() + 1 + word.len() <= width => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
    }
    lines
}

pub fn bundle(context: &Context, target: &str, maintainer: &str) -> Result<()> {
    if !target.contains("linux") {
        bail!(
            "{target} is not a Linux target: build in the container of tools/bundler/linux, see \
             the Containerfile there"
        );
    }
    let arch = target.split('-').next().unwrap_or_default().to_owned();
    let version = version(&context.version, context.revision().as_deref());
    let seconds = commit_time(&context.root)?;
    let root = context.fresh("stage")?;
    stage(context, target, &root, &version, seconds)?;
    let package = Package {
        linked: elf::linked(&root)?,
        root,
        edition: context.edition,
        version,
        seconds,
        maintainer,
        arch,
    };
    for library in &package.linked {
        library.check_glibc(NEWEST_GLIBC)?;
    }
    settle(&package.root, seconds)?;
    let (folder, flatpak) = (context.fresh("deb")?, context.fresh("flatpak")?);
    let installer = context.fresh("installer")?;
    let script = context.root.join("crates/meshroom/bundle/linux/install.sh");
    let script = fs::read_to_string(script)?
        .replace("@NAME@", context.edition.product())
        .replace("@COMMAND@", context.edition.command())
        .replace("@ID@", context.edition.identifier())
        .replace("@LIBRARIES@", &LOADED.map(|(library, _)| library).join(" "));
    write_text(&installer.join("install.sh"), &script)?;
    settle(&installer, seconds)?;
    // Compressing takes long: all at once.
    let files = std::thread::scope(|scope| {
        [
            scope.spawn(|| archive(&package, &installer, &context.out)),
            scope.spawn(|| rpm::write(&package, &context.out)),
            scope.spawn(|| deb::write(&package, &folder, &context.out)),
            scope.spawn(|| flatpak::write(&package, &flatpak, &context.out)),
        ]
        .map(|thread| thread.join().expect("does not panic"))
    });
    for file in files {
        tracing::info!("made {}", file?.display());
    }
    Ok(())
}

/// Meshroom's version as packages order them: `2026.1.0-develop` at the commit `139-4534ad9` is
/// `2026.1.0~develop139.4534ad9`, which is older than `2026.1.0`. A release has no commit.
fn version(version: &str, revision: Option<&str>) -> String {
    match (version.split_once('-'), revision) {
        (Some((number, stage)), Some(revision)) => {
            format!("{number}~{stage}{}", revision.replace('-', "."))
        }
        (Some((number, stage)), None) => format!("{number}~{stage}"),
        (None, _) => version.to_owned(),
    }
}

/// When the commit was made, or now outside a repository.
fn commit_time(root: &Path) -> Result<i64> {
    let output = Command::new("git")
        .current_dir(root)
        .args(["log", "-1", "--format=%ct"])
        .output();
    let time = output
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok()?.trim().parse().ok());
    let now = || Ok(std::time::UNIX_EPOCH.elapsed()?.as_secs() as i64);
    time.map_or_else(now, Ok)
}

/// `2026-12-29`, and with `english` as Debian's changelogs have it.
fn date(seconds: i64, format: &str) -> Result<String> {
    let output = Command::new("date")
        .env("LC_ALL", "C")
        .args(["-u", "-d", &format!("@{seconds}"), format])
        .output()?;
    ensure!(output.status.success(), "date failed");
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// Puts all files where they are installed.
fn stage(context: &Context, target: &str, root: &Path, version: &str, seconds: i64) -> Result<()> {
    let built = context.build(target, &PACKAGES)?;
    let (name, identifier) = (context.edition.command(), context.edition.identifier());
    let usr = root.join("usr");
    let (library, share) = (usr.join("lib").join(name), usr.join("share"));
    fs::create_dir_all(&library)?;
    fs::create_dir_all(usr.join("bin"))?;
    put(&built.join("meshroom"), &library.join(name))?;
    put(&built.join("meshroom-worker"), &library.join(WORKER))?;
    link(
        &format!("../lib/{name}/{name}"),
        &usr.join("bin").join(name),
    )?;
    for command in COMMANDS {
        put(&built.join(command), &library.join(command))?;
        // `meshroom-nightly_batch` of a nightly build.
        link(
            &format!("../lib/{name}/{command}"),
            &usr.join("bin").join(command.replacen("meshroom", name, 1)),
        )?;
    }
    context.stage_resources(target, &library)?;
    context.stage_plugins(target, &library.join("plugins"), false)?;

    let source = context.root.join("crates/meshroom/bundle/linux");
    let day = date(seconds, "+%Y-%m-%d")?;
    let kind = if version.contains('~') {
        "development"
    } else {
        "stable"
    };
    // The file, and its place in `share`.
    for (file, place) in [
        (
            "meshroom.desktop",
            format!("applications/{identifier}.desktop"),
        ),
        (
            "metainfo.xml",
            format!("metainfo/{identifier}.metainfo.xml"),
        ),
        ("mime.xml", format!("mime/packages/{identifier}.xml")),
        ("meshroom.1", format!("man/man1/{name}.1")),
    ] {
        let text =
            fs::read_to_string(source.join(file)).with_context(|| format!("cannot read {file}"))?;
        let text = (text.replace("@VERSION@", version))
            .replace("@DATE@", &day)
            .replace("@TYPE@", kind)
            .replace("@NAME@", context.edition.product())
            .replace("@COMMAND@", name)
            .replace("@ID@", identifier);
        write_text(&share.join(place), &text)?;
    }
    compress(&share.join(format!("man/man1/{name}.1")))?;
    let icons = share.join("icons/hicolor");
    for entry in fs::read_dir(source.join(context.edition.icons("icons")))? {
        let icon = entry?.path();
        let (stem, extension) = (icon.file_stem(), icon.extension());
        let (Some(size), Some(extension)) = (stem, extension) else {
            continue;
        };
        let (size, extension) = (size.to_string_lossy(), extension.to_string_lossy());
        let folder = match &*extension {
            "svg" => "scalable".to_owned(),
            "png" => format!("{size}x{size}"),
            _ => continue,
        };
        let folder = icons.join(folder).join("apps");
        fs::create_dir_all(&folder)?;
        put(&icon, &folder.join(format!("{identifier}.{extension}")))?;
    }
    Ok(())
}

fn write_text(file: &Path, text: &str) -> Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, text).with_context(|| format!("cannot write {}", file.display()))
}

/// Replaces a file by its `.gz`, without its name and time in it.
fn compress(file: &Path) -> Result<()> {
    run(Command::new("gzip").args(["-9", "-n", "-f"]).arg(file))
}

#[cfg(unix)]
fn link(target: &str, file: &Path) -> Result<()> {
    Ok(std::os::unix::fs::symlink(target, file)?)
}

#[cfg(not(unix))]
fn link(_: &str, _: &Path) -> Result<()> {
    bail!("packages for Linux are made on Linux")
}

/// All files and folders in `folder`, each with its path in it, folders before what is in them.
fn walk(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_owned()];
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(&next)? {
            let entry = entry?;
            // Not through links.
            if entry.file_type()?.is_dir() {
                open.push(entry.path());
            }
            found.push(entry.path().strip_prefix(folder)?.to_owned());
        }
    }
    found.sort();
    Ok(found)
}

/// Whether a file is a program or a library.
fn is_elf(file: &Path) -> Result<bool> {
    use std::io::Read as _;
    let mut start = Vec::new();
    fs::File::open(file)?.take(4).read_to_end(&mut start)?;
    Ok(start == b"\x7fELF")
}

/// Whether to run a file: programs and scripts, not libraries.
fn mode(file: &Path) -> Result<u32> {
    let library = file.extension().is_some_and(|e| e == "so");
    let script = file.extension().is_some_and(|e| e == "sh");
    Ok(if file.is_dir() || script || (is_elf(file)? && !library) {
        0o755
    } else {
        0o644
    })
}

/// Gives all files their permissions, whatever they have in the repository, and the same time.
#[cfg(unix)]
fn settle(root: &Path, seconds: i64) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    for path in walk(root)? {
        let file = root.join(path);
        if !file.is_symlink() {
            fs::set_permissions(&file, fs::Permissions::from_mode(mode(&file)?))?;
        }
    }
    run(Command::new("find").arg(root).args([
        "-exec",
        "touch",
        "-h",
        "-d",
        &format!("@{seconds}"),
        "{}",
        "+",
    ]))
}

#[cfg(not(unix))]
fn settle(_: &Path, _: i64) -> Result<()> {
    bail!("packages for Linux are made on Linux")
}

/// The files without a package, to run from any folder, or to install with the script in the folder
/// `installer`.
fn archive(package: &Package, installer: &Path, out: &Path) -> Result<PathBuf> {
    let folder = format!(
        "{}-{}-linux-{}",
        package.name(),
        package.version,
        package.arch
    );
    let file = out.join(format!("{folder}.tar.gz"));
    run(Command::new("tar")
        .args([
            "--create",
            "--gzip",
            "--sort=name",
            "--owner=0",
            "--group=0",
        ])
        .args(["--numeric-owner", "--format=gnu"])
        .arg(format!("--transform=flags=r;s,^usr,{folder},"))
        .arg(format!(
            "--transform=flags=r;s,^install.sh,{folder}/install.sh,"
        ))
        .arg("--file")
        .arg(&file)
        .arg("--directory")
        .arg(&package.root)
        .arg("usr")
        .arg("--directory")
        .arg(installer)
        .arg("install.sh"))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_ordered() {
        assert_eq!(
            version("2026.1.0-develop", Some("139-4534ad9-dirty")),
            "2026.1.0~develop139.4534ad9.dirty"
        );
        assert_eq!(version("2026.1.0", Some("139-4534ad9")), "2026.1.0");
        assert_eq!(version("2026.1.0-develop", None), "2026.1.0~develop");
    }
}
