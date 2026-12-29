//! The package for Debian, Ubuntu and what derives from them, written by `dpkg-deb`.

use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Result, bail};

use super::{
    DESCRIPTION, HOMEPAGE, LOADED, Package, compress, date, settle, walk, wrap, write_text,
};
use crate::run;

/// Not needed for all that Meshroom does, but installed unless the user says otherwise.
const RECOMMENDED: [&str; 9] = [
    // A driver for Vulkan. NVIDIA's own has one, too.
    "mesa-vulkan-drivers | vulkan-icd",
    // Dialogs to open and save files.
    "xdg-desktop-portal-gtk | xdg-desktop-portal-backend",
    // Films.
    "gstreamer1.0-plugins-base",
    "gstreamer1.0-plugins-good",
    "gstreamer1.0-plugins-bad",
    "gstreamer1.0-libav",
    "libgstreamer1.0-0t64 | libgstreamer1.0-0",
    // HEIC photos. Older releases have the second one in the first.
    "libheif1",
    "libheif-plugin-libde265",
];
/// The preview of scenes draws meshes with it.
const SUGGESTED: &str = "blender, gstreamer1.0-plugins-ugly";

/// What Debian's checker, lintian, finds wrongly.
const OVERRIDES: &str = "\
# No copy of the C library: its translation to Rust, a crate.
@NAME@: embedded-library *libyaml*
# Not uploaded to Debian.
@NAME@: initial-upload-closes-no-bugs *
";

/// Writes the package, staged in `folder`, into `out`.
pub fn write(package: &Package, folder: &Path, out: &Path) -> Result<PathBuf> {
    let arch = match &*package.arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    let name = package.name();
    let version = format!("{}-1", package.version);
    // `cp`, as links have to stay links.
    run(Command::new("cp")
        .arg("--archive")
        .arg(package.root.join("usr"))
        .arg(folder))?;

    let documents = folder.join("usr/share/doc").join(name);
    write_text(&documents.join("copyright"), &copyright(package))?;
    let day = date(package.seconds, "+%a, %d %b %Y %H:%M:%S +0000")?;
    let changes = format!(
        "{name} ({version}) unstable; urgency=medium\n\n  * See {HOMEPAGE}\n\n -- {}  {day}\n",
        package.maintainer
    );
    write_text(&documents.join("changelog.Debian"), &changes)?;
    compress(&documents.join("changelog.Debian"))?;
    write_text(
        &folder.join("usr/share/lintian/overrides").join(name),
        &OVERRIDES.replace("@NAME@", name),
    )?;

    let mut size = 0;
    let mut sums = Command::new("md5sum");
    sums.current_dir(folder);
    for path in walk(folder)? {
        let file = folder.join(&path);
        // As `dpkg-gencontrol` counts: whole kibibytes, and one for each folder and link.
        size += if file.is_symlink() || file.is_dir() {
            1
        } else {
            sums.arg(&path);
            fs::metadata(&file)?.len().div_ceil(1024)
        };
    }
    let sums = sums.output()?;
    let control = control(package, &version, arch, size)?;
    write_text(&folder.join("DEBIAN/control"), &control)?;
    write_text(
        &folder.join("DEBIAN/md5sums"),
        &String::from_utf8(sums.stdout)?,
    )?;
    settle(folder, package.seconds)?;

    let file = out.join(format!("{name}_{version}_{arch}.deb"));
    // xz: Debian 11 and older know no zstd, and Debian itself uses it.
    run(Command::new("dpkg-deb")
        .env("SOURCE_DATE_EPOCH", package.seconds.to_string())
        .args(["--root-owner-group", "-Zxz", "--build"])
        .arg(folder)
        .arg(&file))?;
    Ok(file)
}

fn control(package: &Package, version: &str, arch: &str, size: u64) -> Result<String> {
    let mut depends = Vec::new();
    for linked in &package.linked {
        let name = match &*linked.library {
            // glibc's, of which each architecture has its own loader.
            "libc.so.6" => {
                let version = linked.newest("GLIBC").unwrap_or_default();
                let version: Vec<String> = version.iter().map(u32::to_string).collect();
                format!("libc6 (>= {})", version.join("."))
            }
            "libm.so.6" | "libdl.so.2" | "libpthread.so.0" | "librt.so.1" => continue,
            loader if loader.starts_with("ld-linux") => continue,
            "libgcc_s.so.1" => "libgcc-s1".into(),
            "libstdc++.so.6" => "libstdc++6".into(),
            "libssl.so.3" | "libcrypto.so.3" => "libssl3t64 | libssl3".into(),
            other => match LOADED.iter().find(|(library, _)| *library == other) {
                Some((_, name)) => (*name).to_owned(),
                None => bail!("the package of {other} in Debian is not known: add it to deb.rs"),
            },
        };
        depends.push(name);
    }
    depends.extend(LOADED.map(|(_, name)| name.to_owned()));
    // `fc-match`, by which Meshroom finds the system's fonts.
    depends.extend(["fontconfig", "ca-certificates"].map(String::from));
    depends.sort();
    depends.dedup();

    let mut control = format!(
        "Package: {}\nVersion: {version}\nArchitecture: {arch}\nMaintainer: {}\n\
         Installed-Size: {size}\nDepends: {}\nRecommends: {}\nSuggests: {SUGGESTED}\n\
         Section: graphics\nPriority: optional\nHomepage: {HOMEPAGE}\nDescription: {}\n",
        package.name(),
        package.maintainer,
        depends.join(", "),
        RECOMMENDED.join(", "),
        // Debian's begin small and are no sentence.
        package.summary().replacen('R', "r", 1),
    );
    for line in wrap(DESCRIPTION, 78) {
        writeln!(control, " {}", if line.is_empty() { "." } else { &line })?;
    }
    Ok(control)
}

/// Debian's file about copyright, in its format for machines.
fn copyright(package: &Package) -> String {
    let name = package.name();
    format!(
        "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n\
         Upstream-Name: Meshroom\nUpstream-Contact: {}\nSource: {HOMEPAGE}\n\
         Comment:\n The notices of what Meshroom is derived from, and the license texts of all\n \
         libraries that are built in, are in /usr/lib/{name}/licenses and in the folder\n \
         licenses of each plugin in /usr/lib/{name}/plugins.\n\
         \n\
         Files: *\nCopyright: 2026 Philipp Remy\n 2010-2026 AliceVision contributors\nLicense: MPL-2.0\n \
         On Debian systems, the text of the Mozilla Public License 2.0 is in\n \
         /usr/share/common-licenses/MPL-2.0.\n",
        package.maintainer
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::elf::Linked;

    #[test]
    fn dependencies_come_from_the_programs() {
        let linked = |library: &str, versions: &[&str]| Linked {
            library: library.into(),
            versions: versions.iter().map(|v| (*v).to_owned()).collect(),
        };
        let mut package = Package {
            root: PathBuf::new(),
            edition: crate::edition::Edition { nightly: true },
            linked: vec![
                linked("ld-linux-x86-64.so.2", &["GLIBC_2.3"]),
                linked("libc.so.6", &["GLIBC_2.9", "GLIBC_2.34"]),
                linked("libcrypto.so.3", &["OPENSSL_3.0.0"]),
                linked("libssl.so.3", &["OPENSSL_3.0.0"]),
            ],
            version: "1~develop".into(),
            seconds: 0,
            maintainer: "A <a@b>",
            arch: "x86_64".into(),
        };
        let text = control(&package, "1~develop-1", "amd64", 5).unwrap();
        let depends = text.lines().find(|l| l.starts_with("Depends: ")).unwrap();
        assert!(text.starts_with("Package: meshroom-nightly\n"));
        assert!(depends.contains("libc6 (>= 2.34)"));
        assert_eq!(depends.matches("libssl3t64 | libssl3").count(), 1);
        assert!(depends.contains("libvulkan1"));
        assert!(text.contains("\n .\n"));
        assert!(
            text.lines()
                .skip_while(|l| !l.starts_with("Desc"))
                .all(|l| l.len() <= 80)
        );
        // Nothing is left out in silence.
        package.linked.push(linked("libfoo.so.1", &[]));
        assert!(control(&package, "1", "amd64", 5).is_err());
    }
}
