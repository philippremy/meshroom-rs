//! The package for Fedora, Enterprise Linux and openSUSE, written by the crate `rpm`.
//!
//! What it needs is named by the libraries' files, as `rpmbuild` does it: the distributions call
//! their packages differently.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Result, anyhow};
use rpm::{BuildConfig, CompressionWithLevel, Dependency, FileOptions, PackageBuilder};

use super::{DESCRIPTION, HOMEPAGE, LOADED, Package, mode, walk, wrap};

/// Installed unless the user says otherwise. The first names are Fedora's, those after them
/// openSUSE's: `dnf` and `zypper` leave out what they do not know.
const RECOMMENDED: [&str; 15] = [
    "mesa-vulkan-drivers",
    "xdg-desktop-portal",
    "gstreamer1-plugins-base",
    "gstreamer1-plugins-good",
    "gstreamer1-plugins-bad-free",
    "gstreamer1-plugin-libav",
    "gstreamer-plugins-base",
    "gstreamer-plugins-good",
    "gstreamer-plugins-bad",
    "gstreamer-plugins-libav",
    // HEIC photos. The second one, which decodes them, is in RPM Fusion.
    "libheif",
    "libheif-freeworld",
    "libheif1",
    "libvulkan_radeon",
    "libvulkan_intel",
];

/// The folders that belong to other packages: all others are the package's own.
const SHARED: [&str; 12] = [
    "usr",
    "usr/bin",
    "usr/lib",
    "usr/share",
    "usr/share/applications",
    "usr/share/icons",
    "usr/share/licenses",
    "usr/share/man",
    "usr/share/man/man1",
    "usr/share/metainfo",
    "usr/share/mime",
    "usr/share/mime/packages",
];

pub fn write(package: &Package, out: &Path) -> Result<PathBuf> {
    const RELEASE: &str = "1";
    let time = u32::try_from(package.seconds)?;
    let config = BuildConfig::default()
        .compression(CompressionWithLevel::Zstd(19))
        .source_date(time);
    let mut builder = PackageBuilder::new(
        package.name(),
        &package.version,
        "MPL-2.0",
        &package.arch,
        &package.summary(),
    );
    builder
        .using_config(config)
        .release(RELEASE)
        .url(HOMEPAGE)
        .description(wrap(DESCRIPTION, 79).join("\n"))
        .packager(package.maintainer)
        // The same for every build of a commit.
        .build_host(package.name())
        .add_changelog_entry(
            format!("{} - {}-{RELEASE}", package.maintainer, package.version),
            format!("- See {HOMEPAGE}"),
            time,
        );
    for path in walk(&package.root)? {
        let file = package.root.join(&path);
        let path = path
            .to_str()
            .ok_or_else(|| anyhow!("{path:?} has no name"))?;
        let place = format!("/{path}");
        if file.is_symlink() {
            let target = fs::read_link(&file)?;
            builder.with_symlink(FileOptions::symlink(place, target.to_string_lossy()))?;
        } else if file.is_dir() {
            if !SHARED.contains(&path) && !path.starts_with("usr/share/icons/hicolor") {
                builder.with_dir_entry(FileOptions::dir(place).permissions(0o755))?;
            }
        } else {
            let options = FileOptions::new(&place).permissions(mode(&file)? as u16);
            let options = if path.contains("/licenses/") {
                options.license()
            } else if path.contains("/man/") {
                options.doc()
            } else {
                options
            };
            builder.with_file(&file, options)?;
        }
    }
    for need in needs(package) {
        builder.requires(Dependency::any(need));
    }
    for name in RECOMMENDED {
        builder.recommends(Dependency::any(name));
    }
    builder.suggests(Dependency::any("blender"));
    let file = out.join(format!(
        "{}-{}-{RELEASE}.{}.rpm",
        package.name(),
        package.version,
        package.arch
    ));
    builder.build()?.write_file(&file)?;
    Ok(file)
}

/// As `rpmbuild` finds them: `libc.so.6(GLIBC_2.34)(64bit)`.
fn needs(package: &Package) -> Vec<String> {
    let mut needs = Vec::new();
    for linked in &package.linked {
        needs.push(format!("{}()(64bit)", linked.library));
        for version in &linked.versions {
            needs.push(format!("{}({version})(64bit)", linked.library));
        }
    }
    needs.extend(LOADED.map(|(library, _)| format!("{library}()(64bit)")));
    // `fc-match`; the icons' folders; certificates for downloads.
    needs.extend(["fontconfig", "hicolor-icon-theme", "ca-certificates"].map(String::from));
    needs.sort();
    needs.dedup();
    needs
}
