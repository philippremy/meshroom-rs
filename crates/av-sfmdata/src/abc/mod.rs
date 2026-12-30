//! Alembic (`.abc`): the scene as upstream's `AlembicExporter` and `AlembicImporter` lay it out,
//! so Meshroom, Maya and Blender read what is written here and this reads what they write.
//!
//! The scene is a hierarchy of transforms, `mvgRoot` with `mvgCameras`, `mvgCamerasUndefined`,
//! `mvgCloud` (the points and the survey points) and `mvgAncestors`. A camera is an xform with
//! the pose and a camera below it with the lens and, as user properties, everything else.

mod external;
mod read;
mod write;

pub use external::read as read_external;
#[cfg(test)]
pub(crate) use read::from_archive;
pub use read::read;
#[cfg(test)]
pub(crate) use write::archive;
pub use write::{AnimatedCamera, Frame, Keyframe, write, write_animated};

use av_core::Version;

/// The version of the layout, which is that of the `.sfm` format.
pub const VERSION: Version = Version::new(1, 2, 14);

/// The AliceVision release that upstream's files name.
const ALICEVISION_VERSION: [u32; 3] = [3, 4, 0];

pub(crate) const MAX_ID: u32 = av_core::UNDEFINED_INDEX;

#[cfg(test)]
#[path = "../../tests/unit/abc/mod.rs"]
mod tests;
