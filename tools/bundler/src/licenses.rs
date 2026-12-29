//! The licenses of what a package contains: `COPYING.md`, the originals of
//! AliceVision, Meshroom and the others that the port is derived from, and the
//! texts of all crates that are built in, from their sources as Cargo has them.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail};
use serde_json::Value;

use crate::{Context, copy_folder, put};

const REPOSITORY: &str = "https://github.com/philippremy/meshroom-rs";

/// What the bundler has the texts of, for crates that come without: the first
/// that a crate offers is taken.
const STANDARD: [&str; 5] = ["MIT", "Apache-2.0", "BSD-3-Clause", "BSL-1.0", "MPL-2.0"];

/// How deep in a crate's folder to look: C libraries come with their own.
const DEPTH: usize = 4;

/// A crate that is built in.
struct Library {
    name: String,
    version: String,
    license: String,
    authors: Vec<String>,
    folder: PathBuf,
    /// Named in its manifest, if it is no usual name.
    file: Option<PathBuf>,
}

impl Context {
    /// Stages in `out` the licenses of a package of the crates that Cargo builds
    /// for `target` in `folder` with `arguments`.
    pub fn stage_licenses(
        &self,
        product: &str,
        folder: &Path,
        target: &str,
        arguments: &[&str],
        out: &Path,
    ) -> Result<()> {
        copy_folder(&self.root.join("licenses"), out)?;
        put(
            &self.root.join("crates/av-features/src/vlfeat/COPYING"),
            &out.join("derived/VLFeat.txt"),
        )?;
        let libraries = libraries(folder, target, arguments)?;
        let data = self.root.join("tools/bundler/data");
        let copying = fs::read_to_string(data.join("COPYING.md"))?;
        let copying = copying
            .replace("{product}", product)
            .replace("{repository}", REPOSITORY)
            .replace("{source}", &self.source())
            .replace("{lgpl}", &lgpl(&libraries))
            .replace("{libraries}\n", &table(&libraries));
        write(&out.join("COPYING.md"), &copying)?;
        let texts = texts(&libraries, &data.join("standard-licenses"))?;
        write(&out.join("THIRD-PARTY-LICENSES.txt"), &texts)?;
        Ok(())
    }

    /// Where the source of this very build is.
    fn source(&self) -> String {
        let output = Command::new("git")
            .current_dir(&self.root)
            .args(["rev-parse", "HEAD"])
            .output();
        let commit = output
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| String::from_utf8(output.stdout).ok());
        match commit {
            Some(commit) => format!("{REPOSITORY}/tree/{}", commit.trim()),
            None => REPOSITORY.into(),
        }
    }
}

/// Writes a new file: one that is there may be a link to the repository's.
fn write(file: &Path, text: &str) -> Result<()> {
    if file.exists() {
        fs::remove_file(file)?;
    }
    Ok(fs::write(file, text)?)
}

/// The crates from elsewhere that are built in, by name.
fn libraries(folder: &Path, target: &str, arguments: &[&str]) -> Result<Vec<Library>> {
    // `cargo tree` knows which features are on, and so which crates are used;
    // `cargo metadata` where they are.
    let tree = cargo(folder, |cargo| {
        cargo
            .args(["tree", "--edges", "normal", "--prefix", "none"])
            .args(["--format", "{p}", "--target", target])
            .args(arguments)
    })?;
    let metadata = cargo(folder, |cargo| {
        cargo
            .args(["metadata", "--format-version", "1"])
            .args(["--filter-platform", target])
    })?;
    let metadata: Value = serde_json::from_str(&metadata)?;
    let packages = metadata["packages"].as_array().context("no packages")?;
    let mut known = BTreeMap::new();
    for package in packages {
        let text = |name: &str| package[name].as_str().map(str::to_owned);
        let name = text("name").context("a package has no name")?;
        let version = text("version").context("a package has no version")?;
        known.insert((name, version), package);
    }

    let mut found = BTreeMap::new();
    for line in tree.lines() {
        let mut words = line.split_whitespace();
        let (Some(name), Some(version)) = (words.next(), words.next()) else {
            continue;
        };
        let key = (name.to_owned(), version.trim_start_matches('v').to_owned());
        let package = known
            .get(&key)
            .with_context(|| format!("cargo metadata does not have {line}"))?;
        // The port's own have no source.
        if package["source"].is_null() {
            continue;
        }
        let manifest = PathBuf::from(package["manifest_path"].as_str().unwrap_or_default());
        let folder = manifest.parent().unwrap_or(Path::new("")).to_owned();
        let file = package["license_file"].as_str().map(|f| folder.join(f));
        let library = Library {
            license: match package["license"].as_str() {
                Some(license) => license.replace('/', " OR ").replace("  ", " "),
                None if file.is_some() => "its own, see the texts".into(),
                None => bail!("{name} {} names no license", key.1),
            },
            authors: package["authors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            name: key.0.clone(),
            version: key.1.clone(),
            folder,
            file,
        };
        found.insert(key, library);
    }
    Ok(found.into_values().collect())
}

fn cargo(folder: &Path, arguments: impl Fn(&mut Command) -> &mut Command) -> Result<String> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
    let output = arguments(cargo.current_dir(folder))
        .stderr(std::process::Stdio::inherit())
        .output()?;
    if !output.status.success() {
        bail!("cargo cannot list the crates: {}", output.status);
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// What the LGPL asks to be said, if it applies.
fn lgpl(libraries: &[Library]) -> String {
    let mut text = String::new();
    for library in libraries {
        if library.license.starts_with("LGPL") {
            let _ = write!(
                text,
                "\nThis program uses the library `{}`, which is covered by the GNU Lesser General \
                 Public License 2.1. You may change that library and build this program with it, \
                 from the source code above, and reverse engineer this program to debug such changes.\n",
                library.name
            );
        }
    }
    text
}

fn table(libraries: &[Library]) -> String {
    libraries.iter().fold(String::new(), |mut rows, library| {
        let Library {
            name,
            version,
            license,
            ..
        } = library;
        let _ = writeln!(
            rows,
            "| {name} | {version} | {license} | <https://crates.io/crates/{name}/{version}> |"
        );
        rows
    })
}

/// All crates' license texts, each once, under the names of those that have it.
fn texts(libraries: &[Library], standard: &Path) -> Result<String> {
    // By their words, as many differ only in where the lines break.
    let mut texts: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
    let mut add = |name: String, text: String| {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let (names, _) = texts.entry(words).or_insert_with(|| (Vec::new(), text));
        if names.last() != Some(&name) {
            names.push(name);
        }
    };
    for library in libraries {
        let title = format!("{} {}", library.name, library.version);
        let mut files = Vec::new();
        license_files(&library.folder, DEPTH, &mut files)?;
        files.extend(library.file.clone());
        files.sort();
        files.dedup();
        files.retain(|file| !declined(&library.license, file));
        let mut without = true;
        for file in &files {
            let text = String::from_utf8_lossy(&fs::read(file)?).replace("\r\n", "\n");
            // Some are links that were packed as the path they lead to.
            if text.split_whitespace().nth(1).is_some() {
                add(title.clone(), text);
                without = false;
            }
        }
        if without {
            for license in chosen(&library.license)
                .with_context(|| format!("{title} has no license text ({})", library.license))?
            {
                let text = fs::read_to_string(standard.join(format!("{license}.txt")))?;
                // These are written for a copyright notice before them.
                let text = if matches!(license, "MIT" | "BSD-3-Clause" | "BSL-1.0") {
                    let holders = if library.authors.is_empty() {
                        format!("The {} contributors", library.name)
                    } else {
                        library.authors.join(", ")
                    };
                    format!("Copyright (c) {holders}\n\n{text}")
                } else {
                    text
                };
                add(title.clone(), text);
            }
        }
    }
    // In the crates' order.
    let mut texts: Vec<_> = texts.into_values().collect();
    texts.sort();
    let line = "=".repeat(80);
    let mut all = String::from(
        "The licenses of the libraries that this program is built with. COPYING.md lists them.\n",
    );
    for (names, text) in texts {
        let _ = write!(
            all,
            "\n{line}\n{}\n{line}\n\n{}\n",
            names.join(", "),
            text.trim_matches('\n')
        );
    }
    Ok(all)
}

/// The files in a crate's folder that are named as licenses are.
fn license_files(folder: &Path, depth: usize, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder).with_context(|| format!("no {}", folder.display()))? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.to_lowercase();
        if path.is_dir() {
            let unused = ["test", "example", "bench", "asset", "doc", "."];
            if depth > 1 && !unused.iter().any(|start| name.starts_with(start)) {
                license_files(&path, depth - 1, files)?;
            }
            continue;
        }
        let named = [
            "license",
            "licence",
            "copying",
            "copyright",
            "notice",
            "unlicense",
            "third_party",
            "third-party",
            "thirdparty",
        ];
        let code = [".rs", ".c", ".h", ".py", ".html", ".json", ".toml", ".hbs"];
        if named.iter().any(|start| name.starts_with(start))
            && !code.iter().any(|end| name.ends_with(end))
        {
            files.push(path);
        }
    }
    Ok(())
}

/// Whether the file is of a license that is not made use of, as the crate
/// offers others.
fn declined(license: &str, file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_uppercase();
    license.contains(" OR ") && (name.contains("GPL") || name.contains("COMMERCIAL"))
}

/// The standard licenses that satisfy a crate's expression; none if the
/// bundler lacks the text of one.
fn chosen(license: &str) -> Option<Vec<&'static str>> {
    license
        .split(" AND ")
        .map(|part| {
            let offered: Vec<_> = part
                .trim_matches(['(', ')'])
                .split(" OR ")
                .map(str::trim)
                .collect();
            STANDARD.into_iter().find(|name| offered.contains(name))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_license_with_a_text_is_chosen() {
        assert_eq!(chosen("Apache-2.0 OR MIT"), Some(vec!["MIT"]));
        assert_eq!(
            chosen("(Zlib OR Apache-2.0) AND BSD-3-Clause"),
            Some(vec!["Apache-2.0", "BSD-3-Clause"])
        );
        assert_eq!(chosen("MIT AND Unicode-3.0"), None);
    }

    #[test]
    fn licenses_not_made_use_of_are_left_out() {
        let either = "Apache-2.0 OR GPL-2.0-only";
        assert!(declined(either, Path::new("LICENSE-GPLv2")));
        assert!(!declined(either, Path::new("LICENSE-APACHE")));
        assert!(!declined("LGPL-2.1", Path::new("LICENSE-LGPL")));
    }

    /// Of the worker, which has few crates, and of a plugin with many.
    #[test]
    fn packages_have_all_licenses() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = root.join("tmp/bundler-test/licenses");
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).unwrap();
        let context = Context::new(root.clone(), "licenses").unwrap();
        let target = crate::host().unwrap();
        let plugin = root.join("plugins/alicevision");
        context
            .stage_licenses("AliceVision", &plugin, &target, &[], &out)
            .unwrap();
        let read = |name: &str| fs::read_to_string(out.join(name)).unwrap();
        let copying = read("COPYING.md");
        assert!(copying.contains("| rawler | "), "{copying}");
        assert!(copying.contains("the library `rawler`"));
        // Used by the segmentation plugin alone.
        assert!(!copying.contains("| burn | "));
        for left in [
            "{product}",
            "{repository}",
            "{source}",
            "{lgpl}",
            "{libraries}",
        ] {
            assert!(!copying.contains(left), "{left}");
        }
        let texts = read("THIRD-PARTY-LICENSES.txt");
        assert!(texts.contains("GNU LESSER GENERAL PUBLIC LICENSE"));
        for original in [
            "AliceVision/COPYING.md",
            "AliceVision/LICENSE-MIT-libmv.md",
            "Meshroom/COPYING.md",
            "derived/OpenImageIO.txt",
            "derived/VLFeat.txt",
        ] {
            assert!(out.join(original).is_file(), "{original}");
        }
        fs::remove_dir_all(&out).unwrap();
    }
}
