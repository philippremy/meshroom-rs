//! The system's own interface fonts, so that Meshroom reads like the other
//! programs on it: San Francisco on macOS, Segoe UI on Windows, and what
//! fontconfig calls `sans-serif` and `monospace` elsewhere. egui's own fonts
//! stay behind them for characters they lack, and the icons last.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

use crate::icons;

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (family, name, found) in [
        (FontFamily::Proportional, "system sans-serif", load(&sans())),
        (FontFamily::Monospace, "system monospace", load(&mono())),
    ] {
        match found {
            Some((path, data)) => {
                tracing::debug!("{name}: {}", path.display());
                fonts.font_data.insert(name.into(), Arc::new(data));
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, name.into());
            }
            None => tracing::debug!("no {name} font found: using egui's"),
        }
    }
    fonts
        .font_data
        .insert("icons".into(), Arc::new(icons::font()));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("icons".into());
    }
    ctx.set_fonts(fonts);
}

/// A font file, and the face in it for a collection.
struct Face {
    path: PathBuf,
    index: u32,
}

impl Face {
    fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            index: 0,
        }
    }
}

/// The first of the faces that can be read, as a font egui can draw with.
fn load(faces: &[Face]) -> Option<(PathBuf, FontData)> {
    faces.iter().find_map(|face| {
        let outline = matches!(
            face.path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("ttf" | "otf" | "ttc" | "otc")
        );
        let bytes = outline.then(|| std::fs::read(&face.path).ok())??;
        let mut data = FontData::from_owned(bytes);
        data.index = face.index;
        Some((face.path.clone(), data))
    })
}

#[cfg(target_os = "macos")]
fn sans() -> Vec<Face> {
    let fonts = Path::new("/System/Library/Fonts");
    vec![
        Face::at(fonts.join("SFNS.ttf")),
        Face::at(fonts.join("HelveticaNeue.ttc")),
    ]
}

#[cfg(target_os = "macos")]
fn mono() -> Vec<Face> {
    let fonts = Path::new("/System/Library/Fonts");
    vec![
        Face::at(fonts.join("SFNSMono.ttf")),
        Face::at(fonts.join("Menlo.ttc")),
    ]
}

#[cfg(windows)]
fn windows_fonts() -> PathBuf {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&windows).join("Fonts")
}

#[cfg(windows)]
fn sans() -> Vec<Face> {
    let fonts = windows_fonts();
    vec![
        Face::at(fonts.join("SegUIVar.ttf")),
        Face::at(fonts.join("segoeui.ttf")),
    ]
}

#[cfg(windows)]
fn mono() -> Vec<Face> {
    let fonts = windows_fonts();
    vec![
        Face::at(fonts.join("CascadiaMono.ttf")),
        Face::at(fonts.join("consola.ttf")),
    ]
}

#[cfg(not(any(target_os = "macos", windows)))]
fn sans() -> Vec<Face> {
    fontconfig("sans-serif")
        .into_iter()
        .chain([
            Face::at("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            Face::at("/usr/share/fonts/TTF/DejaVuSans.ttf"),
        ])
        .collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn mono() -> Vec<Face> {
    fontconfig("monospace")
        .into_iter()
        .chain([
            Face::at("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"),
            Face::at("/usr/share/fonts/TTF/DejaVuSansMono.ttf"),
        ])
        .collect()
}

/// What fontconfig gives for a generic family, asked of `fc-match` so that
/// no C library is linked.
#[cfg(not(any(target_os = "macos", windows)))]
fn fontconfig(family: &str) -> Option<Face> {
    let output = std::process::Command::new("fc-match")
        .args(["--format", "%{file}\n%{index}", family])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_fc_match(&String::from_utf8_lossy(&output.stdout))
}

#[cfg_attr(any(target_os = "macos", windows), allow(dead_code))]
fn parse_fc_match(out: &str) -> Option<Face> {
    let mut lines = out.lines();
    let path = lines.next().filter(|p| !p.is_empty())?;
    let index = lines
        .next()
        .and_then(|i| i.trim().parse().ok())
        .unwrap_or(0);
    Some(Face {
        path: path.into(),
        index,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fc_match_output() {
        let face = parse_fc_match("/usr/share/fonts/noto/NotoSansCJK-Regular.ttc\n2").unwrap();
        assert_eq!(
            face.path,
            Path::new("/usr/share/fonts/noto/NotoSansCJK-Regular.ttc")
        );
        assert_eq!(face.index, 2);
        assert!(parse_fc_match("").is_none());
    }

    #[test]
    fn only_outline_fonts() {
        assert!(load(&[Face::at("/nonexistent/font.pcf.gz")]).is_none());
    }
}
