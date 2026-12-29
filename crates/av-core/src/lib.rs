//! Shared foundations: system information, containers, numerics.
//!
//! Ports the upstream modules: system, stl, utils, numeric.

mod format;
mod hash;
#[doc(hidden)]
pub mod processor;
pub mod progress;
pub mod svd;

use std::fmt;

pub use format::format_g;
pub use hash::IdHasher;

/// Identifier of a view, pose, intrinsic, landmark and so on.
pub type IndexT = u32;

/// Upstream's marker for "no index". Files may contain it.
pub const UNDEFINED_INDEX: IndexT = IndexT::MAX;

/// A three part version number, as stored in scene files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub revision: u32,
}

impl Version {
    pub const fn new(major: u32, minor: u32, revision: u32) -> Self {
        Self {
            major,
            minor,
            revision,
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.revision)
    }
}

/// A name that none of an enum's variants has.
#[derive(Debug, thiserror::Error)]
#[error("unknown {kind} '{name}'")]
pub struct UnknownName {
    pub kind: &'static str,
    pub name: String,
}

/// Declares an enum whose variants have fixed names in files and on the command line.
/// Parsing ignores case, as upstream does.
#[macro_export]
macro_rules! named_enum {
    ($(#[$meta:meta])* $name:ident as $kind:literal { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.name())
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::UnknownName;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|v| v.name().eq_ignore_ascii_case(text))
                    .ok_or_else(|| $crate::UnknownName {
                        kind: $kind,
                        name: text.to_owned(),
                    })
            }
        }
    };
}
