//! Builds Meshroom for people to install: `Meshroom.app` on macOS, an NSIS
//! installer on Windows, a .deb, an .rpm and an archive on Linux. Each builds the release executables (cross-compiling
//! where it can) and the plugins, stages their data, has cargo-packager
//! assemble the package (not on Linux, see `linux.rs`), and does what
//! cargo-packager does not: the plugins' bundles, the icon and the signature.
//!
//! Run from the repository: `cargo bundler macos`, `cargo bundler windows`,
//! `cargo bundler linux` (an alias in `.cargo/config.toml`). The result is in `tmp/bundle`.

// Meshroom's own downloader. By path, as `meshroom-core` would bring the
// port's dependencies into this workspace. So it may use nothing else of that
// crate.
#[allow(dead_code)]
#[path = "../../../crates/meshroom-core/src/downloads.rs"]
mod downloads;
mod edition;
mod legacy;
mod licenses;
mod linux;
mod macos;
mod plugins;
mod windows;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64},
};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use downloads::DownloadFile;
use edition::Edition;

/// What packages call the program that runs those in plugins.
const WORKER: &str = "MeshroomWorker";
/// The programs without a window, for scripts and servers, called as upstream's.
const COMMANDS: [&str; 2] = ["meshroom_batch", "meshroom_compute"];
/// What is built for a package, apart from the plugins.
const PACKAGES: [&str; 3] = ["meshroom", "meshroom-worker", "meshroom-cli"];
const DESCRIPTION: &str = "Photogrammetry: a Rust port of AliceVision's Meshroom";

/// The Cargo profile that packages are built with, unless another is asked for.
const RELEASE: &str = "release";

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
        #[command(flatten)]
        edition: Edition,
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
        #[command(flatten)]
        edition: Edition,
    },
    /// Meshroom for Linux: a .deb, an .rpm, a .flatpak and a .tar.gz to unpack anywhere. Built on Linux, best
    /// in the container of tools/bundler/linux, so that they also run on older systems. Needs
    /// readelf (binutils), dpkg-deb and flatpak.
    Linux {
        #[command(flatten)]
        options: Options,
        #[command(flatten)]
        edition: Edition,
        /// Who answers for the packages, as they name them.
        #[arg(long, default_value = linux::MAINTAINER)]
        maintainer: String,
    },
    /// Compiles Meshroom.icon and MeshroomNightly.icon (Icon Composer) in
    /// crates/meshroom/bundle into the macOS icons that bundles use, in
    /// bundle/macos and bundle/macos-nightly. Needs Xcode's actool.
    Icons,
    /// Meshroom's plugins alone, AliceVision among them, for this machine, into
    /// tmp/bundle/plugins, and the worker that loads them, next to Cargo's
    /// executables: set MESHROOM_PLUGINS_PATH to that folder to use them with a
    /// Meshroom built by Cargo.
    Plugins,
    /// Legacy: AliceVision without Meshroom, as upstream installs it, with
    /// its programs as aliceVision_<name> executables, into
    /// tmp/bundle/alicevision. To put in the place of upstream's.
    Alicevision {
        #[command(flatten)]
        options: Options,
    },
}

#[derive(Args)]
struct Options {
    /// The Rust target to build for (default: this machine, or
    /// x86_64-pc-windows-gnullvm for Windows elsewhere).
    #[arg(long)]
    target: Option<String>,
    /// The Cargo profile to build with: `nightly` is faster to build.
    #[arg(long, default_value = RELEASE)]
    profile: String,
}

/// The repository, and where packages go.
struct Context {
    root: PathBuf,
    out: PathBuf,
    version: String,
    edition: Edition,
    /// The Cargo profile.
    profile: String,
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
        Commands::Macos {
            options,
            edition,
            p12,
        } => {
            let target = options.target.clone().unwrap_or(host()?);
            let context = Context::new(root, "macos")?.with(edition, options.profile);
            macos::bundle(&context, &target, p12.as_deref())
        }
        Commands::Windows { options, edition } => {
            let host = host()?;
            let target = options.target.clone().unwrap_or_else(|| {
                if host.contains("windows") {
                    "x86_64-pc-windows-msvc".into()
                } else {
                    "x86_64-pc-windows-gnullvm".into()
                }
            });
            let context = Context::new(root, "windows")?.with(edition, options.profile);
            windows::bundle(&context, &target)
        }
        Commands::Linux {
            options,
            edition,
            maintainer,
        } => {
            let target = options.target.clone().unwrap_or(host()?);
            let context = Context::new(root, "linux")?.with(edition, options.profile);
            linux::bundle(&context, &target, &maintainer)
        }
        Commands::Icons => [false, true]
            .into_iter()
            .try_for_each(|nightly| macos::compile_icons(&root, Edition { nightly })),
        Commands::Plugins => {
            let context = Context::new(root, "plugins")?;
            let out = context.fresh("")?;
            let host = host()?;
            context.stage_plugins(&host, &out, host.contains("apple"))?;
            let worker = context.build(&host, &PACKAGES[1..])?;
            tracing::info!(
                "made {}, and the worker and the commands in {}",
                out.display(),
                worker.display()
            );
            Ok(())
        }
        Commands::Alicevision { options } => {
            let target = options.target.clone().unwrap_or(host()?);
            let context =
                Context::new(root, "alicevision")?.with(Edition::default(), options.profile);
            legacy::install(&context, &target)
        }
    }
}

impl Context {
    fn new(root: PathBuf, platform: &str) -> Result<Self> {
        Ok(Self {
            out: root.join("tmp/bundle").join(platform),
            version: version(&root)?,
            root,
            edition: Edition::default(),
            profile: RELEASE.to_owned(),
        })
    }

    fn with(self, edition: Edition, profile: String) -> Self {
        Self {
            edition,
            profile,
            ..self
        }
    }

    /// Builds these executables for `target`, and gives the folder they are
    /// in.
    fn build(&self, target: &str, packages: &[&str]) -> Result<PathBuf> {
        tracing::info!("building {} for {target}", packages.join(" and "));
        let mut arguments: Vec<&str> = packages.iter().flat_map(|p| ["-p", p]).collect();
        if self.edition.nightly && packages.contains(&"meshroom") {
            arguments.extend(["--features", "meshroom/nightly"]);
        }
        self.cargo(&self.root, target, &arguments)
    }

    /// Builds the crate or workspace in `folder`, and gives the folder its
    /// programs are in.
    fn cargo(&self, folder: &Path, target: &str, arguments: &[&str]) -> Result<PathBuf> {
        self.cargo_with("build", folder, target, arguments)
    }

    /// The same with another of Cargo's commands that builds.
    fn cargo_with(
        &self,
        command: &str,
        folder: &Path,
        target: &str,
        arguments: &[&str],
    ) -> Result<PathBuf> {
        let host = host()?;
        let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
        cargo
            .current_dir(folder)
            .args([command, "--profile", &self.profile]);
        if target != host {
            cargo.args(["--target", target]);
        }
        // Last: they may end with some for the compiler.
        cargo.args(arguments);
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
        // Cargo names the folder after the profile, but for this one.
        built.push(match &*self.profile {
            "dev" => "debug",
            profile => profile,
        });
        Ok(built)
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

    /// Stages Meshroom's own data: the templates, which upstream has in its
    /// repository, and the licenses.
    fn stage_resources(&self, target: &str, resources: &Path) -> Result<()> {
        let templates = self.root.join("tools/bundler/data/templates");
        copy_folder(&templates, &resources.join("templates"))?;
        let licenses = resources.join("licenses");
        let packages: Vec<&str> = PACKAGES.iter().flat_map(|p| ["-p", p]).collect();
        self.stage_licenses("Meshroom", &self.root, target, &packages, &licenses)?;
        put(
            &(self.root).join("crates/meshroom/assets/MaterialIcons-LICENSE.txt"),
            &licenses.join("derived/MaterialIcons.txt"),
        )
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

    /// cargo-packager's resources for the folders in `resources`: a glob copies
    /// only files, so each is named.
    fn resources(&self, resources: &Path) -> Result<serde_json::Value> {
        let mut folders = Vec::new();
        for entry in fs::read_dir(resources)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            folders.push(serde_json::json!({
                "src": entry.path().display().to_string(),
                "target": name,
            }));
        }
        Ok(folders.into())
    }

    /// The commit that is built, as `139-4534ad9`: how many there are up to it,
    /// so that later ones are higher, and its hash, with `-dirty` if files
    /// differ from it. None outside a repository.
    fn revision(&self) -> Option<String> {
        let git = |arguments: &[&str]| {
            let output = Command::new("git")
                .current_dir(&self.root)
                .args(arguments)
                .output()
                .ok()?;
            let text = String::from_utf8(output.stdout).ok()?.trim().to_owned();
            (output.status.success() && !text.is_empty()).then_some(text)
        };
        if git(&["rev-parse", "--is-shallow-repository"]).as_deref() == Some("true") {
            tracing::warn!(
                "this clone has not all commits, so their number, by which systems tell which of two \
                 builds is newer, is wrong: clone all of them (fetch-depth: 0)"
            );
        }
        let count = git(&["rev-list", "--count", "HEAD"])?;
        // Never a tag's name.
        let commit = git(&["describe", "--always", "--dirty", "--exclude", "*"])?;
        Some(format!("{count}-{commit}"))
    }

    /// The ported programs and their versions, from
    /// `plugins/alicevision/programs.list`.
    fn programs(&self) -> Result<Vec<(String, String)>> {
        let list = fs::read_to_string(self.root.join("plugins/alicevision/programs.list"))?;
        list.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|line| {
                let words: Vec<_> = line.split_whitespace().collect();
                let [name, _module, version] = words[..] else {
                    bail!("programs.list: cannot read '{line}'");
                };
                Ok((name.to_owned(), version.to_owned()))
            })
            .collect()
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
        "productName": context.edition.product(),
        "version": context.version,
        "identifier": context.edition.identifier(),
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

/// A hard link where possible, but never on Linux: its packages change permissions and times, which
/// must not reach the repository's files, and should have no such links.
fn put(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        fs::remove_file(to)?;
    }
    if cfg!(target_os = "linux") || fs::hard_link(from, to).is_err() {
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
