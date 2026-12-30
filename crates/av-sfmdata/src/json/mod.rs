//! Upstream's `.sfm` JSON format.
//!
//! It is written by Boost.PropertyTree, so every scalar is a string and an empty list or object
//! is the empty string.

mod read;
mod write;

use av_core::Version;

pub(crate) use read::legacy_models;
pub use read::{from_value, partial_from_value};
pub use write::{to_value, write};

/// The newest version of the format, which is the one written.
pub const VERSION: Version = Version::new(1, 2, 14);

#[cfg(test)]
#[path = "../../tests/unit/json/mod.rs"]
mod tests;
