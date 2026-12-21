//! Builds Meshroom for people to install: `Meshroom.app` on macOS, an NSIS
//! installer on Windows. Each builds the release executables (cross-compiling
//! where it can), stages AliceVision's data, has cargo-packager assemble the
//! package, and does what cargo-packager does not: the `aliceVision_<name>`
//! programs, the icon and the signature.
//!
//! Run from the repository: `cargo bundler macos`, `cargo bundler windows`
//! (an alias in `.cargo/config.toml`). The result is in `tmp/bundle`.

mod macos;
mod windows;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail};
use clap::{Args, Parser, Subcommand};

/// What every package is called and says about itself.
const PRODUCT: &str = "Meshroom";
const IDENTIFIER: &str = "de.philippremy.meshroom-rs";
const DESCRIPTION: &str = "Photogrammetry: a Rust port of AliceVision's Meshroom";
/// The vocabulary tree, bundled only if asked for: Meshroom downloads it.
const VOCABULARY_TREE: &str = "vlfeat_K80L3.SIFT.tree";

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
}

#[derive(Args)]
struct Options {
    /// The Rust target to build for (default: this machine, or
    /// x86_64-pc-windows-gnullvm for Windows elsewhere).
    #[arg(long)]
    target: Option<String>,
    /// An upstream installation whose share/aliceVision (camera database,
    /// colour configuration) and share/meshroom (templates) are bundled.
    #[arg(long, env = "ALICEVISION_INSTALL")]
    install: Option<PathBuf>,
    /// Bundle the vocabulary tree (266 MB) too.
    #[arg(long)]
    voctree: bool,
}

/// The repository, and where packages go.
struct Context {
    root: PathBuf,
    out: PathBuf,
    install: PathBuf,
    version: String,
    voctree: bool,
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
            let context = Context::new(root, "macos", &options)?;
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
            let context = Context::new(root, "windows", &options)?;
            windows::bundle(&context, &target)
        }
        Commands::Icons => macos::compile_icons(&root),
    }
}

impl Context {
    fn new(root: PathBuf, platform: &str, options: &Options) -> Result<Self> {
        let install = options
            .install
            .clone()
            .unwrap_or_else(|| root.join("tmp/baseline/install"));
        let data = install.join("share/aliceVision");
        if !data.join("cameraSensors.db").is_file() {
            bail!(
                "no camera database in {}: give an upstream installation with --install",
                data.display()
            );
        }
        Ok(Self {
            out: root.join("tmp/bundle").join(platform),
            version: version(&root)?,
            root,
            install,
            voctree: options.voctree,
        })
    }

    /// Builds Meshroom and AliceVision's programs for `target`, and gives the
    /// folder they are in.
    fn build(&self, target: &str) -> Result<PathBuf> {
        let host = host()?;
        let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
        cargo.current_dir(&self.root).args([
            "build",
            "--release",
            "-p",
            "meshroom",
            "-p",
            "alicevision",
        ]);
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
        }
        tracing::info!("building for {target}");
        run(&mut cargo)?;
        let mut folder = target_directory(&self.root)?;
        if target != host {
            folder.push(target);
        }
        Ok(folder.join("release"))
    }

    /// Stages AliceVision's data, as it is to be installed: flat, as
    /// Meshroom finds it next to it (`crates/meshroom/src/bundle.rs`).
    fn stage_resources(&self, resources: &Path) -> Result<()> {
        let data = self.install.join("share/aliceVision");
        fs::create_dir_all(resources.join("templates"))?;
        fs::create_dir_all(resources.join("licenses"))?;
        put(
            &data.join("cameraSensors.db"),
            &resources.join("cameraSensors.db"),
        )?;
        put(&data.join("config.ocio"), &resources.join("config.ocio"))?;
        copy_folder(&data.join("luts"), &resources.join("luts"))?;
        for entry in fs::read_dir(&data)? {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name == "COPYING.md" || name.starts_with("LICENSE-") {
                put(&path, &resources.join("licenses").join(&*name))?;
            }
        }
        if self.voctree {
            let tree = data.join(VOCABULARY_TREE);
            if !tree.is_file() {
                bail!("no vocabulary tree in {}", data.display());
            }
            put(&tree, &resources.join(VOCABULARY_TREE))?;
        }
        let templates = self.install.join("share/meshroom");
        let mut count = 0;
        for entry in fs::read_dir(&templates)
            .with_context(|| format!("no templates in {}", templates.display()))?
        {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "mgt") {
                put(
                    &path,
                    &resources.join("templates").join(path.file_name().unwrap()),
                )?;
                count += 1;
            }
        }
        if count == 0 {
            bail!("no templates in {}", templates.display());
        }
        Ok(())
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

/// A hard link where possible: the vocabulary tree alone is 266 MB.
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
        let destination = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_folder(&path, &destination)?;
        } else {
            put(&path, &destination)?;
        }
    }
    Ok(())
}
