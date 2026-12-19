//! Image features.
//!
//! Ports the upstream modules: feature, and VLFeat from nonFree/sift.

mod regions;
pub mod sift;
pub mod vlfeat;

pub use regions::{Descriptors, PointFeature, Regions, read_descriptors, read_features};

av_core::named_enum! {
    /// The algorithm that described a feature.
    DescriberType as "describer type" {
        Unknown = "unknown",
        Uninitialized = "uninitialized",
        Sift = "sift",
        SiftFloat = "sift_float",
        SiftUpright = "sift_upright",
        DspSift = "dspsift",
        Akaze = "akaze",
        AkazeLiop = "akaze_liop",
        AkazeMldb = "akaze_mldb",
        Cctag3 = "cctag3",
        Cctag4 = "cctag4",
        SiftOcv = "sift_ocv",
        AkazeOcv = "akaze_ocv",
        AprilTag16h5 = "tag16h5",
        Roma = "roma",
    }
}

/// The numbers upstream's enum gives the types, which some file formats store.
const CODES: &[(DescriberType, u8)] = {
    use DescriberType::*;
    &[
        (Unknown, 0),
        (Uninitialized, 1),
        (Sift, 10),
        (SiftFloat, 11),
        (SiftUpright, 12),
        (DspSift, 13),
        (Akaze, 20),
        (AkazeLiop, 21),
        (AkazeMldb, 22),
        (Cctag3, 30),
        (Cctag4, 31),
        (SiftOcv, 40),
        (AkazeOcv, 41),
        (AprilTag16h5, 50),
        (Roma, 100),
    ]
};

impl DescriberType {
    /// What one inlier of this type weighs when a model is asked for strong support.
    pub fn support_weight(self) -> f32 {
        match self {
            Self::Cctag3 | Self::Cctag4 | Self::AprilTag16h5 | Self::Unknown => 1.0,
            _ => 0.14,
        }
    }

    pub fn code(self) -> u8 {
        CODES
            .iter()
            .find(|(kind, _)| *kind == self)
            .map_or(0, |&(_, code)| code)
    }

    pub fn from_code(code: u8) -> Option<Self> {
        CODES
            .iter()
            .find(|&&(_, c)| c == code)
            .map(|&(kind, _)| kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_has_its_own_code() {
        for &kind in DescriberType::ALL {
            assert_eq!(DescriberType::from_code(kind.code()), Some(kind));
        }
    }
}
