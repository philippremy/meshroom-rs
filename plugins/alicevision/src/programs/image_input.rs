//! `--input` of programs that take a scene or images.

use std::path::{Path, PathBuf};

use anyhow::{Context, ensure};
use av_image::{is_image, is_raw};
use regex::Regex;

pub fn is_scene(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    ["sfm", "json", "abc", "usda"]
        .iter()
        .any(|e| extension == *e)
}

/// Upstream's pattern for paths: `#` stands for a digit, `@` for one or more, `?` for any
/// character and `*` for any number of them.
pub struct Pattern(Regex);

impl Pattern {
    pub fn new(pattern: &str) -> anyhow::Result<Self> {
        let mut regex = String::from("(?s)^");
        for c in pattern.chars() {
            match c {
                '#' => regex.push_str("[0-9]"),
                '@' => regex.push_str("[0-9]+"),
                '?' => regex.push('.'),
                '*' => regex.push_str(".*"),
                c => regex.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
            }
        }
        regex.push('$');
        let regex = Regex::new(&regex).with_context(|| format!("cannot use '{pattern}'"))?;
        Ok(Self(regex))
    }

    /// Whether all of a path is as the pattern says, with `/` between folders on any system.
    pub fn fits(&self, path: &Path) -> bool {
        self.0.is_match(&generic(&path.to_string_lossy()))
    }
}

fn generic(path: &str) -> String {
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    }
}

/// The images `input` stands for, in order: itself, those in it, or those it fits as a pattern
/// for the names in a folder.
pub fn find_images(input: &str) -> anyhow::Result<Vec<PathBuf>> {
    let path = Path::new(input);
    if path.is_file() {
        return Ok(vec![path.to_owned()]);
    }
    let (folder, pattern) = if path.is_dir() {
        (path, None)
    } else {
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        (folder.unwrap_or(Path::new(".")), Some(Pattern::new(&name)?))
    };
    let entries = std::fs::read_dir(folder)
        .with_context(|| format!("cannot list the folder '{}'", folder.display()))?;
    let mut images = Vec::new();
    for entry in entries {
        let entry = entry.with_context(|| format!("cannot list '{}'", folder.display()))?;
        let path = entry.path();
        let fits = (pattern.as_ref()).is_none_or(|p| p.fits(Path::new(&entry.file_name())));
        if fits && path.is_file() && (is_image(&path) || is_raw(&path)) {
            images.push(path);
        }
    }
    images.sort();
    ensure!(!images.is_empty(), "There are no images at '{input}'.");
    Ok(images)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_are_for_whole_paths() {
        let fits = |pattern: &str, path: &str| Pattern::new(pattern).unwrap().fits(path.as_ref());
        assert!(fits("*_macbeth.*", "/a/b_macbeth.jpg"));
        assert!(!fits("*_macbeth.*", "/a/b_macbethXjpg"));
        assert!(fits("a##.?xr", "a12.exr"));
        assert!(!fits("a##.?xr", "a1.exr"));
        assert!(fits("a@.exr", "a123.exr"));
        // Upstream takes these for parts of a regular expression.
        assert!(fits("a (1)+.jpg", "a (1)+.jpg"));
    }
}
