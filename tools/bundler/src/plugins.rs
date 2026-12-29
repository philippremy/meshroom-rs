//! Stages Meshroom's plugins, AliceVision among them: each in a macOS bundle
//! ("loadable bundle") of its own, or in a folder, as `docs/plugins.md` says.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use serde_json::Value;

use crate::{
    Context, copy_folder, downloads::DownloadFile, macos::MINIMUM_SYSTEM, node_programs, put,
};

/// Where a staged plugin's files go.
pub struct Place {
    /// The bundle, or the folder.
    root: PathBuf,
    /// `plugin.json`, the nodes, licences and data.
    data: PathBuf,
    /// The library or the executables.
    code: PathBuf,
}

impl Place {
    /// For the plugin called `name` in `out`, emptied.
    fn new(out: &Path, name: &str, bundle: bool) -> Result<Self> {
        let place = if bundle {
            let root = out.join(format!("{name}.bundle"));
            let contents = root.join("Contents");
            Self {
                root,
                data: contents.join("Resources"),
                code: contents.join("MacOS"),
            }
        } else {
            let root = out.join(name);
            Self {
                data: root.clone(),
                code: root.join("bin"),
                root,
            }
        };
        if place.root.exists() {
            fs::remove_dir_all(&place.root)?;
        }
        fs::create_dir_all(&place.data)?;
        fs::create_dir_all(&place.code)?;
        Ok(place)
    }
}

impl Context {
    /// Builds the plugins in `plugins` and stages them in `out`, in bundles or
    /// folders.
    pub fn stage_plugins(&self, target: &str, out: &Path, bundles: bool) -> Result<()> {
        for entry in fs::read_dir(self.root.join("plugins"))? {
            let source = entry?.path();
            if source.join("plugin.json").is_file() {
                self.stage_plugin(target, &source, out, bundles)?;
            }
        }
        Ok(())
    }

    /// Stages what the plugin in the folder `source` has in its `data` folder,
    /// and the files that its `bundle.json` lists, which are too large or too
    /// often new for the repository: downloaded, from a version that is pinned
    /// there, so that a package can be made again.
    pub fn stage_data(&self, source: &Path, out: &Path) -> Result<()> {
        if source.join("data").is_dir() {
            copy_folder(&source.join("data"), out)?;
        }
        if let Ok(list) = fs::read(source.join("bundle.json")) {
            let files: Vec<DownloadFile> =
                serde_json::from_slice(&list).context("cannot read a plugin's bundle.json")?;
            for file in &files {
                put(&self.download(file)?, &out.join(&*file.file))?;
            }
        }
        Ok(())
    }

    /// Stages the plugin in the folder `source`: its description, nodes, data
    /// and licences, and the library its description names, or without one the
    /// executables its nodes run.
    fn stage_plugin(&self, target: &str, source: &Path, out: &Path, bundle: bool) -> Result<()> {
        let description: Value = serde_json::from_slice(&fs::read(source.join("plugin.json"))?)?;
        let text = |name: &str| description[name].as_str().map(str::to_owned);
        let name = text("name").context("a plugin has no name")?;
        tracing::info!("building the plugin {name} for {target}");
        let place = Place::new(out, &name, bundle)?;

        let mut main = None;
        if let Some(library) = text("library") {
            // A bundle's has its plain name.
            let file = if bundle {
                library
            } else {
                library_file(target, &library)
            };
            let version = text("version").context("a plugin has no version")?;
            let code = place.code.strip_prefix(out)?.join(&file);
            let identity = identity(target, &code, &version)?;
            let built = self.build_library(source, target, &identity)?;
            put(&built, &place.code.join(&file))?;
            main = Some(file);
        } else {
            let built = self.cargo(source, target, &[])?;
            for program in node_programs(&source.join("nodes"))? {
                let program = format!("{program}{}", executable_suffix(target));
                put(&built.join(&program), &place.code.join(&program))?;
                main.get_or_insert(program);
            }
        }

        put(&source.join("plugin.json"), &place.data.join("plugin.json"))?;
        self.stage_data(source, &place.data)?;
        for folder in ["nodes", "licenses"] {
            if source.join(folder).is_dir() {
                copy_folder(&source.join(folder), &place.data.join(folder))?;
            }
        }
        let licenses = place.data.join("licenses");
        self.stage_licenses(&name, source, target, &[], &licenses)?;
        if bundle {
            let version = text("version").context("a plugin has no version")?;
            information(self.edition.identifier(), &name, &version, main.as_deref())
                .to_file_xml(place.root.join("Contents/Info.plist"))?;
        }
        Ok(())
    }

    /// Builds the library of the crate in `folder` to be loaded at run time,
    /// and gives its file. Only here, so that other builds need not link it.
    /// `identity` has arguments for the linker.
    fn build_library(&self, folder: &Path, target: &str, identity: &[String]) -> Result<PathBuf> {
        let mut arguments = vec!["--lib", "--crate-type", "cdylib", "--"];
        if target.contains("apple") {
            // The crate `buildid`, which CubeCL uses, wants the header of the
            // executable it is in, which a library calls differently.
            arguments.extend([
                "-C",
                "link-arg=-Wl,-alias,__mh_dylib_header,__mh_execute_header",
            ]);
        }
        arguments.extend(identity.iter().flat_map(|a| ["-C", a]));
        let built = self.cargo_with("rustc", folder, target, &arguments)?;
        let manifest = fs::read_to_string(folder.join("Cargo.toml"))?;
        let name = manifest
            .lines()
            .find_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"'))
            .context("a plugin's crate has no name")?;
        Ok(built.join(library_file(target, &name.replace('-', "_"))))
    }
}

/// What a library says about itself, as arguments for the linker: without them, on macOS its name
/// would be the path it was linked to on the building machine, and its versions 0. `code` is its
/// path in the folder of the plugins.
///
/// Mach-O's versions are numbers only, so `3.4.0-develop` is 3.4.0 there (`Info.plist` has all of
/// it), compatible with 3. ELF has none but as a part of the name, for libraries that others are
/// linked with, which these are not: they are loaded by their path.
fn identity(target: &str, code: &Path, version: &str) -> Result<Vec<String>> {
    let file = code.file_name().context("a library has no name")?;
    if target.contains("apple") {
        let numbers = version.split(['-', '+']).next().unwrap_or(version);
        let mut parts = numbers.split('.');
        let compatible = match (parts.next(), parts.next()) {
            // By the rules of Cargo.
            (Some("0"), Some(minor)) => format!("0.{minor}"),
            (Some(major), _) => major.to_owned(),
            (None, _) => numbers.to_owned(),
        };
        Ok(vec![
            format!("link-arg=-Wl,-install_name,@rpath/{}", code.display()),
            format!("link-arg=-Wl,-current_version,{numbers}"),
            format!("link-arg=-Wl,-compatibility_version,{compatible}"),
        ])
    } else if target.contains("windows") {
        Ok(Vec::new())
    } else {
        Ok(vec![format!(
            "link-arg=-Wl,-soname,{}",
            file.to_string_lossy()
        )])
    }
}

/// The file of the library `name`, as the target has them.
fn library_file(target: &str, name: &str) -> String {
    if target.contains("windows") {
        format!("{name}.dll")
    } else if target.contains("apple") {
        format!("lib{name}.dylib")
    } else {
        format!("lib{name}.so")
    }
}

pub fn executable_suffix(target: &str) -> &'static str {
    if target.contains("windows") {
        ".exe"
    } else {
        ""
    }
}

/// The `Info.plist` of a loadable bundle in the application with the identifier `product`.
fn information(product: &str, name: &str, version: &str, executable: Option<&str>) -> plist::Value {
    let mut information = plist::Dictionary::new();
    let identifier = format!("{product}.{name}");
    // Without `-develop`: numbers only, by which macOS compares versions.
    let numbers = version.split('-').next().unwrap_or(version);
    for (key, value) in [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleIdentifier", &identifier),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", name),
        ("CFBundlePackageType", "BNDL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", numbers),
        ("LSMinimumSystemVersion", MINIMUM_SYSTEM),
    ] {
        information.insert(key.into(), value.into());
    }
    if let Some(executable) = executable {
        information.insert("CFBundleExecutable".into(), executable.into());
    }
    information.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libraries_are_named_as_the_system_does() {
        let names = [
            "aarch64-apple-darwin",
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
        ]
        .map(|target| library_file(target, "Mine"));
        assert_eq!(names, ["libMine.dylib", "Mine.dll", "libMine.so"]);
    }

    #[test]
    fn libraries_do_not_name_the_building_machine() {
        let mac = |version| {
            let code = Path::new("Mine.bundle/Contents/MacOS/Mine");
            identity("aarch64-apple-darwin", code, version).unwrap()
        };
        assert_eq!(
            mac("3.4.0-develop"),
            [
                "link-arg=-Wl,-install_name,@rpath/Mine.bundle/Contents/MacOS/Mine",
                "link-arg=-Wl,-current_version,3.4.0",
                "link-arg=-Wl,-compatibility_version,3",
            ]
        );
        assert!(mac("0.2.1")[2].ends_with(",0.2"));
        let linux = identity(
            "x86_64-unknown-linux-gnu",
            Path::new("Mine/bin/libMine.so"),
            "1.0",
        );
        assert_eq!(linux.unwrap(), ["link-arg=-Wl,-soname,libMine.so"]);
    }

    #[test]
    fn plugins_go_where_meshroom_finds_them() {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/bundler-test/place");
        let folder = Place::new(&out, "Mine", false).unwrap();
        assert_eq!(folder.data, out.join("Mine"));
        assert_eq!(folder.code, out.join("Mine/bin"));
        let bundle = Place::new(&out, "Mine", true).unwrap();
        assert_eq!(bundle.data, out.join("Mine.bundle/Contents/Resources"));
        assert_eq!(bundle.code, out.join("Mine.bundle/Contents/MacOS"));
        fs::remove_dir_all(&out).unwrap();

        let information = information("a.b", "Mine", "1.0-develop", Some("Mine"));
        let entry = |key: &str| information.as_dictionary()?.get(key)?.as_string();
        assert_eq!(entry("CFBundlePackageType"), Some("BNDL"));
        assert_eq!(entry("CFBundleExecutable"), Some("Mine"));
        assert_eq!(entry("CFBundleShortVersionString"), Some("1.0-develop"));
        assert_eq!(entry("CFBundleVersion"), Some("1.0"));
        assert!(entry("CFBundleIdentifier").unwrap().ends_with(".Mine"));
    }
}
