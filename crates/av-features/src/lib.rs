//! Image features.
//!
//! Ports the upstream modules: feature.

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
