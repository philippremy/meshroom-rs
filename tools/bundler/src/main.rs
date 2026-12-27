//! Builds Meshroom for people to install: `Meshroom.app` on macOS, an NSIS
//! installer on Windows. Each builds the release executables (cross-compiling
//! where it can), stages AliceVision's data, has cargo-packager assemble the
//! package, and does what cargo-packager does not: the `aliceVision_<name>`
//! programs, the icon and the signature.
//!
//! Run from the repository: `cargo bundler macos`, `cargo bundler windows`
//! (an alias in `.cargo/config.toml`). The result is in `tmp/bundle`.

// Meshroom's own downloader. By path, as `meshroom-core` would bring the
// port's dependencies into this workspace.
#[allow(dead_code)]
#[path = "../../../crates/meshroom-core/src/downloads.rs"]
mod downloads;
mod macos;
mod windows;

use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64},
};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use downloads::DownloadFile;

/// What every package is called and says about itself.
const PRODUCT: &str = "Meshroom";
const IDENTIFIER: &str = "de.philippremy.meshroom-rs";
const DESCRIPTION: &str = "Photogrammetry: a Rust port of AliceVision's Meshroom";
/// The camera database, at version 1.1.0 of its repository. Upstream's build
/// takes the latest (`src/cmake/SensorDB.cmake`); pinned here, so that a
/// package can be made again. To update: the commit, the hash and the size.
const CAMERA_DATABASE: DownloadFile = DownloadFile {
    file: Cow::Borrowed("cameraSensors.db"),
    url: Cow::Borrowed(
        "https://raw.githubusercontent.com/alicevision/sensordb/\
         be2a3ac4c9b5644e3037404d4aa4bcbeb3b5caed/cameraSensors.db",
    ),
    sha256: Cow::Borrowed("f9cb349f350756784468dbf8b76fe49b35f09dd347603b7f2154046b511bd731"),
    size: 381_092,
};

#[derive(Parser)]
#[command(about = "Builds Meshroom's application bundle and installers, into tmp/bundle")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Meshroom.app, signed ad hoc unless a certificate is given.
    Macos {
        #[command(flatten)]
        options: Options,
        /// A Developer ID certificate with its key (.p12), to sign with
        /// instead; its password is read from MESHROOM_P12_PASSWORD.
        #[arg(long)]
        p12: Option<PathBuf>,
    },
    /// Meshroom's installer for Windows (NSIS). Built on macOS or Linux, it
    /// needs makensis, and llvm-mingw for the default target.
    Windows {
        #[command(flatten)]
        options: Options,
    },
    /// Compiles crates/meshroom/bundle/Meshroom.icon (Icon Composer) into the
    /// macOS icons that bundles use, in bundle/macos. Needs Xcode's actool.
    Icons,
    /// Meshroom's plugins alone, for this machine, into tmp/bundle/plugins:
    /// set MESHROOM_PLUGINS_PATH to that to use them with a Meshroom built
    /// by Cargo.
    Plugins,
}

#[derive(Args)]
struct Options {
    /// The Rust target to build for (default: this machine, or
    /// x86_64-pc-windows-gnullvm for Windows elsewhere).
    #[arg(long)]
    target: Option<String>,
}

/// The repository, and where packages go.
struct Context {
    root: PathBuf,
    out: PathBuf,
    version: String,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();
    let cli = Cli::parse();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    match cli.command {
        Commands::Macos { options, p12 } => {
            let target = options.target.clone().unwrap_or(host()?);
            let context = Context::new(root, "macos")?;
            macos::bundle(&context, &target, p12.as_deref())
        }
        Commands::Windows { options } => {
            let host = host()?;
            let target = options.target.clone().unwrap_or_else(|| {
                if host.contains("windows") {
                    "x86_64-pc-windows-msvc".into()
                } else {
                    "x86_64-pc-windows-gnullvm".into()
                }
            });
            let context = Context::new(root, "windows")?;
            windows::bundle(&context, &target)
        }
        Commands::Icons => macos::compile_icons(&root),
        Commands::Plugins => {
            let context = Context::new(root, "plugins")?;
            let out = context.out.clone();
            context.stage_plugins(&host()?, &out)?;
            tracing::info!("made {}", out.display());
            Ok(())
        }
    }
}

impl Context {
    fn new(root: PathBuf, platform: &str) -> Result<Self> {
        Ok(Self {
            out: root.join("tmp/bundle").join(platform),
            version: version(&root)?,
            root,
        })
    }

    /// Builds Meshroom and AliceVision's programs for `target`, and gives the
    /// folder they are in.
    fn build(&self, target: &str) -> Result<PathBuf> {
        tracing::info!("building for {target}");
        self.cargo(&self.root, target, &["-p", "meshroom", "-p", "alicevision"])
    }

    /// Builds the workspace in `folder`, and gives the folder its programs are
    /// in.
    fn cargo(&self, folder: &Path, target: &str, arguments: &[&str]) -> Result<PathBuf> {
        let host = host()?;
        let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
        cargo.current_dir(folder).args(["build", "--release"]);
        cargo.args(arguments);
        if target != host {
            cargo.args(["--target", target]);
        }
        // llvm-mingw's clang links for Windows elsewhere.
        if target.ends_with("windows-gnullvm") && !host.contains("windows") {
            let variable = format!(
                "CARGO_TARGET_{}_LINKER",
                target.to_uppercase().replace('-', "_")
            );
            if std::env::var_os(&variable).is_none() {
                let arch = target.split('-').next().unwrap_or("x86_64");
                cargo.env(variable, format!("{arch}-w64-mingw32-clang"));
            }
            #[cfg(unix)]
            cargo.env("PATH", self.windres(target)?);
        }
        run(&mut cargo)?;
        let mut built = target_directory(folder)?;
        if target != host {
            built.push(target);
        }
        Ok(built.join("release"))
    }

    /// The path with a `windres` first that runs llvm-mingw's, which has the
    /// target in its name: a dependency of the plugins (`turso_sdk_kit`) wants
    /// it by the plain one.
    #[cfg(unix)]
    fn windres(&self, target: &str) -> Result<std::ffi::OsString> {
        use std::os::unix::fs::PermissionsExt;
        let arch = target.split('-').next().unwrap_or("x86_64");
        let folder = self.root.join("tmp/bundle/tools").join(target);
        fs::create_dir_all(&folder)?;
        let script = folder.join("windres");
        let text = format!("#!/bin/sh\nexec {arch}-w64-mingw32-windres \"$@\"\n");
        fs::write(&script, text)?;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
        let path = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::iter::once(folder).chain(std::env::split_paths(&path));
        Ok(std::env::join_paths(paths)?)
    }

    /// Builds the plugins in `plugins` and stages each as a folder that
    /// Meshroom finds: its description, nodes and licences, and in `bin` the
    /// programs its nodes run.
    fn stage_plugins(&self, target: &str, out: &Path) -> Result<()> {
        for entry in fs::read_dir(self.root.join("plugins"))? {
            let source = entry?.path();
            if !source.join("plugin.json").is_file() {
                continue;
            }
            let name = source.file_name().unwrap_or_default().to_owned();
            tracing::info!("building the plugin {} for {target}", name.display());
            let built = self.cargo(&source, target, &[])?;
            let plugin = out.join(name);
            if plugin.exists() {
                fs::remove_dir_all(&plugin)?;
            }
            fs::create_dir_all(plugin.join("bin"))?;
            put(&source.join("plugin.json"), &plugin.join("plugin.json"))?;
            for folder in ["nodes", "licenses"] {
                copy_folder(&source.join(folder), &plugin.join(folder))?;
            }
            let extension = if target.contains("windows") {
                ".exe"
            } else {
                ""
            };
            for program in node_programs(&source.join("nodes"))? {
                let program = format!("{program}{extension}");
                put(&built.join(&program), &plugin.join("bin").join(&program))?;
            }
        }
        Ok(())
    }

    /// Stages AliceVision's data, as it is to be installed: flat, as
    /// Meshroom finds it next to it (`crates/meshroom/src/bundle.rs`). What
    /// upstream has in its repository is in `tools/bundler/data`; the camera
    /// database is downloaded. The vocabulary tree is left to Meshroom, which
    /// downloads it when a node needs it.
    fn stage_resources(&self, target: &str, resources: &Path) -> Result<()> {
        let data = self.root.join("tools/bundler/data");
        fs::create_dir_all(resources)?;
        put(&data.join("config.ocio"), &resources.join("config.ocio"))?;
        for folder in ["luts", "templates", "licenses"] {
            copy_folder(&data.join(folder), &resources.join(folder))?;
        }
        put(
            &self.download(&CAMERA_DATABASE)?,
            &resources.join(&*CAMERA_DATABASE.file),
        )?;
        self.stage_plugins(target, &resources.join("plugins"))
    }

    /// The file, downloaded unless an earlier run did. Each version has its
    /// own folder, so that a new one is not taken for the old.
    fn download(&self, download: &DownloadFile) -> Result<PathBuf> {
        let folder = self
            .root
            .join("tmp/bundle/downloads")
            .join(&download.sha256[..16]);
        if !download.is_whole(&folder) {
            tracing::info!("downloading {}", download.url);
            fs::create_dir_all(&folder)?;
            let (received, stop) = (AtomicU64::new(0), AtomicBool::new(false));
            (download.fetch(&folder, 0, &received, &stop))
                .map_err(|e| anyhow!("{}: {e}", download.file))?;
        }
        Ok(folder.join(&*download.file))
    }

    /// cargo-packager's resources for what `stage_resources` staged: a glob
    /// copies only files, so each folder is named.
    fn resources(&self, resources: &Path) -> serde_json::Value {
        let source = |p: &str| resources.join(p).display().to_string();
        serde_json::json!([
            { "src": source("*.*"), "target": "." },
            { "src": source("luts"), "target": "luts" },
            { "src": source("templates"), "target": "templates" },
            { "src": source("licenses"), "target": "licenses" },
            { "src": source("plugins"), "target": "plugins" },
        ])
    }

    /// The ported programs, as `crates/alicevision/programs.list` names them.
    fn programs(&self) -> Result<Vec<String>> {
        let list = fs::read_to_string(self.root.join("crates/alicevision/programs.list"))?;
        Ok(list
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_whitespace().next())
            .map(String::from)
            .collect())
    }

    /// A folder emptied for a package's files.
    fn fresh(&self, name: &str) -> Result<PathBuf> {
        let folder = self.out.join(name);
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }
}

/// The package's configuration for cargo-packager, with what both share.
fn packager_config(
    context: &Context,
    target: &str,
    extra: serde_json::Value,
) -> Result<cargo_packager::Config> {
    let mut config = serde_json::json!({
        "productName": PRODUCT,
        "version": context.version,
        "identifier": IDENTIFIER,
        "description": DESCRIPTION,
        "outDir": context.out,
        "targetTriple": target,
    });
    if let (Some(config), serde_json::Value::Object(extra)) = (config.as_object_mut(), extra) {
        config.extend(extra);
    }
    Ok(serde_json::from_value(config)?)
}

fn package(config: &cargo_packager::Config) -> Result<Vec<PathBuf>> {
    let outputs = cargo_packager::package(config).context("cargo-packager failed")?;
    Ok(outputs.into_iter().flat_map(|o| o.paths).collect())
}

/// This machine's Rust target.
fn host() -> Result<String> {
    let output = Command::new("rustc").arg("-vV").output()?;
    String::from_utf8(output.stdout)?
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(String::from)
        .context("rustc does not say its host")
}

/// The programs that the nodes described in this folder run.
fn node_programs(nodes: &Path) -> Result<Vec<String>> {
    let mut programs = Vec::new();
    for entry in fs::read_dir(nodes)? {
        let path = entry?.path();
        let node: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let command = node["commandLine"].as_str().unwrap_or_default();
        let program = command.split_whitespace().next();
        programs.push(program.context("a node runs no program")?.to_owned());
    }
    programs.sort();
    programs.dedup();
    Ok(programs)
}

fn target_directory(root: &Path) -> Result<PathBuf> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()))
        .current_dir(root)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()?;
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    metadata["target_directory"]
        .as_str()
        .map(PathBuf::from)
        .context("cargo metadata gives no target directory")
}

/// Meshroom's version, from its manifest.
fn version(root: &Path) -> Result<String> {
    let manifest = fs::read_to_string(root.join("crates/meshroom/Cargo.toml"))?;
    manifest
        .lines()
        .find_map(|l| l.strip_prefix("version = \""))
        .and_then(|v| v.strip_suffix('"'))
        .map(String::from)
        .context("no version in crates/meshroom/Cargo.toml")
}

fn run(command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("cannot run {:?}", command.get_program()))?;
    if !status.success() {
        bail!("{:?} failed: {status}", command.get_program());
    }
    Ok(())
}

/// A hard link where possible.
fn put(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        fs::remove_file(to)?;
    }
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to).with_context(|| format!("cannot copy {}", from.display()))?;
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("cannot read {}", from.display()))? {
        let path = entry?.path();
        if path.file_name().is_some_and(|n| n == ".DS_Store") {
            continue;
        }
        let destination = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_folder(&path, &destination)?;
        } else {
            put(&path, &destination)?;
        }
    }
    Ok(())
}
