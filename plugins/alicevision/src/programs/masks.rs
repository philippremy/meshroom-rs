//! What the programs for masks share.

use std::path::{Path, PathBuf};

use anyhow::Context;
use av_image::{Mask, Storage, write_exr_channel};

/// The masks (EXR files) in a folder and its subfolders, sorted.
pub fn list(folder: &str) -> anyhow::Result<Vec<PathBuf>> {
    let mut folders = vec![PathBuf::from(folder)];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        let cannot_list = || format!("cannot list the folder '{}'", folder.display());
        for entry in std::fs::read_dir(&folder).with_context(cannot_list)? {
            let path = entry.with_context(cannot_list)?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "exr") {
                files.push(path);
            }
        }
    }
    files.sort();
    if files.is_empty() {
        tracing::warn!("there are no EXR files in '{folder}'");
    }
    Ok(files)
}

/// Writes a mask into a folder, under the name of the file it is made from.
pub fn write(mask: &Mask, folder: &str, source: &Path) -> anyhow::Result<()> {
    let path = Path::new(folder).join(source.file_name().context("a mask has no name")?);
    let values: Vec<f32> = mask.set.iter().map(|&set| f32::from(set)).collect();
    let size = (mask.width, mask.height);
    write_exr_channel(&path, size, &values, Storage::Half, &Default::default())
        .with_context(|| format!("cannot write '{}'", path.display()))
}
