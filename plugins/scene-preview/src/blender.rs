//! Rendering the lines of a mesh with an installed Blender. In Flatpak's sandbox, programs of the
//! system are not there; it can start them outside of it, if the user allows that.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};
use av_mesh::Mesh;
use serde_json::json;

use crate::overlay::Frame;

/// How to start Blender.
#[derive(Debug, PartialEq)]
pub struct Blender {
    program: PathBuf,
    /// Before Blender's own.
    arguments: Vec<String>,
}

/// The Blender that `command` names: a path, or a name on `PATH`. If that is not there, Blender
/// where its installers put it.
pub fn find(command: &str) -> Result<Blender> {
    if let Ok(information) = std::fs::read_to_string("/.flatpak-info") {
        return outside(command, &information);
    }
    Ok(Blender {
        program: installed_as(command)?,
        arguments: Vec::new(),
    })
}

/// Prints how the system outside of the sandbox starts Blender, one word a line.
const SEARCH: &str = r#"
for name in "$1" /snap/bin/blender; do
    if found=$(command -v "$name"); then echo "$found"; exit; fi
done
if flatpak info org.blender.Blender > /dev/null 2>&1; then
    printf '%s\n' flatpak run org.blender.Blender; exit
fi
exit 1
"#;

/// Blender outside of Flatpak's sandbox, whose description is `information`.
fn outside(command: &str, information: &str) -> Result<Blender> {
    // Meshroom's or that of its nightly builds.
    let application = (information.lines())
        .find_map(|line| line.strip_prefix("name="))
        .context("/.flatpak-info does not name the application")?;
    ensure!(
        may_leave(information),
        "drawing a mesh needs Blender, which Meshroom's Flatpak may not start. To allow it, run\n\
         \n    flatpak override --user --talk-name=org.freedesktop.Flatpak {application}\n\n\
         and start Meshroom again. This lets Meshroom run any program outside of its sandbox. \
         Landmarks are drawn without Blender"
    );
    let found = Command::new("flatpak-spawn")
        .args(["--host", "sh", "-c", SEARCH, "sh", command])
        .stdin(Stdio::null())
        .output()
        .context("cannot run flatpak-spawn")?;
    let words = String::from_utf8_lossy(&found.stdout).into_owned();
    ensure!(
        found.status.success() && !words.trim().is_empty(),
        "'{command}' was not found outside of Meshroom's Flatpak. Drawing a mesh needs Blender: \
         install it from Flathub or blender.org, or set the node's Blender Command to where it is"
    );
    // It also ends when this program does.
    let arguments = ["--host", "--watch-bus"].into_iter().chain(words.lines());
    Ok(Blender {
        program: "flatpak-spawn".into(),
        arguments: arguments.map(str::to_owned).collect(),
    })
}

/// Whether a sandbox may start programs outside of it.
fn may_leave(information: &str) -> bool {
    (information.lines())
        .skip_while(|line| *line != "[Session Bus Policy]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .any(|line| {
            matches!(
                line.split_once('='),
                Some(("org.freedesktop.Flatpak", "talk" | "own"))
            )
        })
}

fn installed_as(command: &str) -> Result<PathBuf> {
    let named = Path::new(command);
    // An application on macOS is a folder.
    let inner = named.join("Contents/MacOS/Blender");
    if inner.is_file() {
        return Ok(inner);
    }
    if named.components().count() > 1 {
        ensure!(named.is_file(), "there is no Blender at '{command}'");
        return Ok(named.to_owned());
    }
    let file = if cfg!(windows) && named.extension().is_none() {
        format!("{command}.exe")
    } else {
        command.to_owned()
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let on_path = std::env::split_paths(&path).map(|folder| folder.join(&file));
    (on_path.chain(installed()))
        .find(|path| path.is_file())
        .with_context(|| {
            format!(
                "'{command}' was not found. Drawing a mesh needs Blender: install it from \
                 blender.org, or set the node's Blender Command to where it is"
            )
        })
}

#[cfg(target_os = "macos")]
fn installed() -> Vec<PathBuf> {
    let application = "Applications/Blender.app/Contents/MacOS/Blender";
    let home = std::env::home_dir().unwrap_or_default();
    vec![Path::new("/").join(application), home.join(application)]
}

/// The latest version first.
#[cfg(windows)]
fn installed() -> Vec<PathBuf> {
    let programs = std::env::var_os("ProgramFiles").unwrap_or_default();
    let folder = Path::new(&programs).join("Blender Foundation");
    let mut versions: Vec<_> = (std::fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let numbers: Vec<u32> = (name.split(|c: char| !c.is_ascii_digit()))
                .filter_map(|part| part.parse().ok())
                .collect();
            (numbers, entry.path().join("blender.exe"))
        })
        .collect();
    versions.sort();
    versions.into_iter().rev().map(|(_, path)| path).collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn installed() -> Vec<PathBuf> {
    vec![PathBuf::from("/snap/bin/blender")]
}

/// A folder for what goes to Blender and back, removed at the end.
pub struct Exchange(PathBuf);

impl Exchange {
    pub fn new(folder: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&folder)
            .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;
        // Blender does not start in this program's folder.
        Ok(Self(std::path::absolute(folder)?))
    }
}

impl Drop for Exchange {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Renders the mesh in each of the frames, white lines on black, and gives each picture's file
/// to `rendered`, after which it is deleted.
pub fn render(
    blender: &Blender,
    exchange: &Exchange,
    mesh: &Mesh,
    shading: &str,
    frames: &[Frame],
    mut rendered: impl FnMut(usize, &Path) -> Result<()>,
) -> Result<()> {
    let folder = &exchange.0;
    let vertices = mesh.points.iter().flat_map(|v| [v.x, v.y, v.z]);
    let mut data: Vec<u8> = vertices.flat_map(|v| (v as f32).to_le_bytes()).collect();
    data.extend(
        mesh.triangles
            .iter()
            .flatten()
            .flat_map(|k| k.to_le_bytes()),
    );
    let mesh_file = folder.join("mesh.bin");
    std::fs::write(&mesh_file, data)?;
    let output = |k: usize| folder.join(format!("{k}.png"));
    let cameras: Vec<_> = (frames.iter().enumerate())
        .map(|(k, frame)| frame.for_blender(&mesh.points, &output(k)))
        .collect();
    let job = json!({
        "mesh": mesh_file, "vertices": mesh.points.len(), "shading": shading, "cameras": cameras,
    });
    let job_file = folder.join("job.json");
    std::fs::write(&job_file, job.to_string())?;
    let script = folder.join("render.py");
    std::fs::write(&script, include_str!("render.py"))?;

    let name = (blender.arguments.last()).map_or_else(
        || blender.program.display().to_string(),
        |blender| format!("{blender} outside of the sandbox"),
    );
    tracing::info!("rendering with '{name}'");
    // It ends when its input does, that is, with this program.
    let mut child = Command::new(&blender.program)
        .args(&blender.arguments)
        .args(["-b", "--factory-startup", "--python-exit-code", "1"])
        .arg("--python")
        .arg(&script)
        .arg("--")
        .arg(&job_file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("cannot start '{name}'"))?;
    let input = child.stdin.take();
    let complaints = BufReader::new(child.stderr.take().expect("is piped"));
    std::thread::spawn(move || {
        for line in complaints.split(b'\n').map_while(Result::ok) {
            tracing::debug!("Blender: {}", String::from_utf8_lossy(&line).trim());
        }
    });
    let mut said = BufReader::new(child.stdout.take().expect("is piped"));
    let mut done = 0;
    let mut result = Ok(());
    let mut line = Vec::new();
    while said.read_until(b'\n', &mut line)? > 0 {
        let text = String::from_utf8_lossy(&line).trim().to_owned();
        line.clear();
        let number = text.strip_prefix("RENDERED ").and_then(|n| n.parse().ok());
        let Some(number) = number else {
            tracing::debug!("Blender: {text}");
            continue;
        };
        result = rendered(number, &output(number));
        if result.is_err() {
            break;
        }
        std::fs::remove_file(output(number))?;
        done += 1;
    }
    drop(input);
    let status = child.wait()?;
    result?;
    if !status.success() || done != frames.len() {
        bail!(
            "Blender ended with {status} after {done} of {} images; the verbose level debug \
             shows what it says",
            frames.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_the_sandbox_has_to_be_allowed() {
        let policy = |name: &str| {
            format!(
                "[Context]\nshared=ipc;\n\n[Session Bus Policy]\n{name}=talk\n\n[Environment]\n"
            )
        };
        assert!(may_leave(&policy("org.freedesktop.Flatpak")));
        assert!(!may_leave(&policy("org.freedesktop.FileManager1")));
        assert!(!may_leave("[Context]\norg.freedesktop.Flatpak=talk\n"));
        for name in ["a.b.mine", "a.b.mine-nightly"] {
            let error = outside("blender", &format!("[Application]\nname={name}\n")).unwrap_err();
            let command = format!("--talk-name=org.freedesktop.Flatpak {name}\n");
            assert!(error.to_string().contains(&command));
        }
    }
}
