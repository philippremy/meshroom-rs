//! The regions of the views being matched.

use std::collections::BTreeMap;

use av_features::DescriberType;

pub use crate::photometric::ViewRegions;

/// The regions of each view, for each describer type.
pub type AllRegions = BTreeMap<DescriberType, ViewRegions>;
