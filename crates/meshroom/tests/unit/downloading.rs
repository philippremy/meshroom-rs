use super::*;

#[test]
fn computing_asks_for_what_its_commands_lack() {
    let commands = [
        (
            "FeatureMatching_1".to_owned(),
            "aliceVision_featureMatching -i a.sfm".to_owned(),
        ),
        (
            "ImageMatching_1".to_owned(),
            "aliceVision_imageMatching --tree \"${ALICEVISION_VOCTREE}\"".to_owned(),
        ),
    ];
    let needed = plugins::needed_downloads(&commands);
    assert_eq!(needed.len(), 1);
    assert_eq!(needed[0].0.variable, "ALICEVISION_VOCTREE");
    assert_eq!(needed[0].1, ["ImageMatching_1"]);
    assert!(plugins::needed_downloads(&commands[..1]).is_empty());
}
