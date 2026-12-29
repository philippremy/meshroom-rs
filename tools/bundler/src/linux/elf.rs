//! What programs and libraries are linked with, as `readelf` says.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    process::Command,
};

use anyhow::{Context as _, Result, ensure};

/// A library that something is linked with.
#[derive(Debug, PartialEq)]
pub struct Linked {
    /// Its file, such as `libc.so.6`.
    pub library: String,
    /// The versions of its symbols that are used, such as `GLIBC_2.34`.
    pub versions: BTreeSet<String>,
}

impl Linked {
    /// The highest version with this name, such as `GLIBC`, as numbers.
    pub fn newest(&self, name: &str) -> Option<Vec<u32>> {
        (self.versions.iter())
            .filter_map(|v| v.strip_prefix(name)?.strip_prefix('_'))
            .filter_map(|v| v.split('.').map(|n| n.parse().ok()).collect())
            .max()
    }

    pub fn check_glibc(&self, newest: [u32; 2]) -> Result<()> {
        if let Some(version) = self.newest("GLIBC") {
            let [major, minor] = newest;
            ensure!(
                version[..] <= newest[..],
                "the programs need {} of glibc {version:?}, newer than {major}.{minor}: build them \
                 in the container of tools/bundler/linux",
                self.library
            );
        }
        Ok(())
    }
}

/// What all programs and libraries in `folder` are linked with, but for each other.
pub fn linked(folder: &Path) -> Result<Vec<Linked>> {
    let mut found = BTreeMap::new();
    for path in super::walk(folder)? {
        let file = folder.join(path);
        if file.is_symlink() || file.is_dir() || !super::is_elf(&file)? {
            continue;
        }
        let output = Command::new("readelf")
            .env("LC_ALL", "C")
            .args(["--wide", "--dynamic", "--version-info"])
            .arg(&file)
            .output()
            .context("cannot run readelf (binutils)")?;
        ensure!(output.status.success(), "readelf {} failed", file.display());
        parse(&String::from_utf8_lossy(&output.stdout), &mut found);
    }
    ensure!(!found.is_empty(), "no programs in {}", folder.display());
    Ok(found
        .into_iter()
        .map(|(library, versions)| Linked { library, versions })
        .collect())
}

fn parse(text: &str, found: &mut BTreeMap<String, BTreeSet<String>>) {
    let word = |text: &str| {
        text.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    // Versions come after the library they are of.
    let mut library = None;
    for line in text.lines() {
        if line.contains("(NEEDED)") {
            if let Some((_, name)) = line.split_once('[') {
                let name = name.trim_end().trim_end_matches(']').to_owned();
                found.entry(name).or_default();
            }
        } else if let Some((_, name)) = line.split_once(" File: ") {
            library = Some(word(name));
        } else if let (Some(library), Some((_, version))) = (&library, line.split_once(" Name: ")) {
            (found.entry(library.clone()).or_default()).insert(word(version));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readelf_is_read() {
        let text = "\
 0x0000000000000001 (NEEDED)             Shared library: [libgcc_s.so.1]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]

Version needs section '.gnu.version_r' contains 1 entry:
 Addr: 0x0000000000000b30  Offset: 0x00000b30  Link: 6 (.dynstr)
  000000: Version: 1  File: libc.so.6  Cnt: 2
  0x0010:   Name: GLIBC_2.4  Flags: none  Version: 9
  0x0020:   Name: GLIBC_2.34  Flags: none  Version: 8
";
        let mut found = BTreeMap::new();
        parse(text, &mut found);
        assert_eq!(found.len(), 2);
        let libc = Linked {
            library: "libc.so.6".into(),
            versions: found["libc.so.6"].clone(),
        };
        assert_eq!(libc.newest("GLIBC"), Some(vec![2, 34]));
        assert!(libc.check_glibc([2, 34]).is_ok());
        assert!(libc.check_glibc([2, 28]).is_err());
    }
}
