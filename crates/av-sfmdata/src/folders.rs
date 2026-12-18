//! Feature and match folders: absolute in memory, relative to the scene file on disk.

use std::io;
use std::path::{Component, Path, PathBuf};

/// The directory that paths in `file` are relative to.
pub fn base_of(file: &Path) -> io::Result<PathBuf> {
    let mut path = std::path::absolute(file)?;
    path.pop();
    Ok(weakly_canonical(&path))
}

pub fn resolve(folders: impl IntoIterator<Item = String>, base: &Path) -> Vec<PathBuf> {
    let mut resolved = Vec::new();
    for folder in folders {
        // Joining an absolute path replaces the base.
        let folder = weakly_canonical(&base.join(folder));
        if !resolved.contains(&folder) {
            resolved.push(folder);
        }
    }
    resolved
}

pub fn relative_to(folder: &Path, base: &Path) -> PathBuf {
    let shared = folder
        .components()
        .zip(base.components())
        .take_while(|(a, b)| a == b)
        .count();
    if shared == 0 {
        return folder.to_owned();
    }
    let up = base.components().skip(shared).map(|_| Component::ParentDir);
    let relative: PathBuf = up.chain(folder.components().skip(shared)).collect();
    if relative.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        relative
    }
}

/// Resolves links and `..` in the part of an absolute path that exists, and removes `.` and
/// `..` textually from the rest.
fn weakly_canonical(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => continue,
            Component::ParentDir => {
                result.pop();
            }
            _ => result.push(component),
        }
        if let Ok(canonical) = result.canonicalize() {
            result = canonical;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths() {
        let relative = |folder, base| relative_to(Path::new(folder), Path::new(base));
        assert_eq!(relative("/a/b/features", "/a/b"), Path::new("features"));
        assert_eq!(
            relative("/a/features", "/a/b/c"),
            Path::new("../../features")
        );
        assert_eq!(relative("/a/b", "/a/b"), Path::new("."));
    }

    #[test]
    fn duplicates_are_dropped() {
        let folders = ["x".to_owned(), "./x".to_owned(), "/n/x".to_owned()];
        assert_eq!(resolve(folders, Path::new("/n")), [PathBuf::from("/n/x")]);
    }
}
