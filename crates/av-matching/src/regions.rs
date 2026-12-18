//! The features and descriptors of views, and the files that hold them.

use std::collections::BTreeMap;
use std::path::Path;

use av_core::IndexT;
use av_features::DescriberType;

pub use crate::photometric::ViewRegions;

/// The regions of each view, for each describer type.
pub type AllRegions = BTreeMap<DescriberType, ViewRegions>;

/// The last of the folders that holds all the files `<view>.<kind>.<extension>`.
pub fn folder_with<'a>(
    folders: &[&'a Path],
    view: IndexT,
    kind: DescriberType,
    extensions: &[&str],
) -> Option<&'a Path> {
    folders.iter().rev().copied().find(|folder| {
        extensions
            .iter()
            .all(|extension| folder.join(format!("{view}.{kind}.{extension}")).is_file())
    })
}
