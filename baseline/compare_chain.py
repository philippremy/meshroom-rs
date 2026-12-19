#!/usr/bin/env python3
"""Runs Meshroom's photogrammetry chain up to the colored point cloud, once with the baseline's
programs only and once with the port's only, and compares the two scenes at the end.

Every node gets the parameters Meshroom passes by default, with the file names Meshroom gives.
The port is run through `aliceVision_<name>` links, as Meshroom would. Both final scenes are
read back with upstream's convertSfMFormat.

The two are not expected to be equal: matching and reconstruction rest on random samples. This
looks for what is plainly wrong.

Usage: python3 -I baseline/compare_chain.py [--set mini6|full] [--side upstream|port|both]
(after baseline/build.sh and `cargo build --release`)
"""
import argparse
import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_expanding import apart, measures, run  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "tmp/baseline"
INSTALL = BASE / "install"
PORT = ROOT / "tmp/target/release/alicevision"
WORK = ROOT / "tmp/compare_chain"
SHARE = INSTALL / "share/aliceVision"
ENVIRONMENT = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"),
               "ALICEVISION_ROOT": str(INSTALL)}


def nodes(images, out):
    """Meshroom's nodes in order, each with the arguments it passes."""
    folder = lambda node: out / node
    init = folder("CameraInit") / "cameraInit.sfm"
    features = folder("FeatureExtraction")
    pairs = folder("ImageMatching") / "imageMatches.txt"
    matches = folder("FeatureMatching")
    tracks = folder("TracksBuilding") / "tracksFile.json"
    relative = folder("RelativePoseEstimating")
    bootstrap = folder("SfMBootStrapping") / "bootstrap.usda"
    expanded = folder("SfMExpanding") / "sfmExpanded.usda"
    transformed = folder("SfMTransform") / "sfmExpanded.usda"
    colored = folder("SfMColorizing") / "sfmData.usda"
    level = {"verboseLevel": "info"}
    yield "CameraInit", "cameraInit", {
        "imageFolder": images, "sensorDatabase": SHARE / "cameraSensors.db",
        "lensCorrectionProfileInfo": "", "lensCorrectionProfileSearchIgnoreCameraModel": True,
        "defaultFieldOfView": 45.0, "groupCameraFallback": "folder",
        "rawColorInterpretation": "LibRawWhiteBalancing", "viewIdMethod": "metadata",
        "isSequence": False, **level, "output": init, "allowSingleView": 1}
    yield "FeatureExtraction", "featureExtraction", {
        "input": init, "masksFolder": "", "maskExtension": "png", "maskInvert": False,
        "describerTypes": "dspsift", "describerPreset": "normal", "describerQuality": "normal",
        "contrastFiltering": "GridSort", "gridFiltering": True, "workingColorSpace": "sRGB",
        "forceCpuExtraction": True, "maxThreads": 0, **level, "output": features}
    yield "ImageMatching", "imageMatching", {
        "input": init, "featuresFolders": features, "method": "SequentialAndVocabularyTree",
        "tree": SHARE / "vlfeat_K80L3.SIFT.tree", "weights": "", "minNbImages": 200,
        "maxDescriptors": 500, "nbMatches": 40, "nbNeighbors": 5, **level, "output": pairs}
    yield "FeatureMatching", "featureMatching", {
        "input": init, "featuresFolders": features, "imagePairsList": pairs,
        "describerTypes": "dspsift", "photometricMatchingMethod": "ANN_L2",
        "geometricEstimator": "acransac", "geometricFilterType": "fundamental_matrix",
        "distanceRatio": 0.8, "maxIteration": 50000, "geometricError": 0.0,
        "knownPosesGeometricErrorMax": 5.0, "minRequired2DMotion": -1.0, "maxMatches": 0,
        "savePutativeMatches": False, "crossMatching": False, "guidedMatching": False,
        "matchFromKnownCameraPoses": False, "exportDebugFiles": False, "randomSeed": 5489,
        **level, "output": matches}
    yield "TracksBuilding", "tracksBuilding", {
        "input": init, "featuresFolders": features, "matchesFolders": matches,
        "describerTypes": "dspsift", "minInputTrackLength": 2,
        "useOnlyMatchesFromInputFolder": False, "filterTrackForks": False, **level,
        "output": tracks}
    yield "RelativePoseEstimating", "relativePoseEstimating", {
        "input": init, "tracksFilename": tracks, "enforcePureRotation": False,
        "countIterations": 1024, "minInliers": 35, "distanceThreshold": 4.0,
        "imagePairsList": pairs, "randomSeed": 5489, **level, "output": relative}
    yield "SfMBootStrapping", "sfmBootstrapping", {
        "input": init, "method": "classic", "tracksFilename": tracks, "pairs": relative,
        "minAngleSoftInitialPair": 5.0, "minAngleHardInitialPair": 1.0,
        "maxAngleInitialPair": 40.0, "initialPairA": "", "initialPairB": "", "randomSeed": 5489,
        **level, "output": bootstrap,
        "outputViewsAndPoses": folder("SfMBootStrapping") / "cameras.sfm"}
    yield "SfMExpanding", "sfmExpanding", {
        "input": bootstrap, "tracksFilename": tracks, "meshFilename": "",
        "localizerEstimatorMaxIterations": 50000, "localizerEstimatorError": 0.0,
        "enableDepthPrior": True, "ignoreMultiviewOnPrior": False,
        "lockScenePreviouslyReconstructed": False, "useLocalBA": True,
        "useTemporalConstraint": False, "localBAGraphDistance": 1, "nbFirstUnstableCameras": 30,
        "maxImagesPerGroup": 30, "bundleAdjustmentMaxOutliers": 50, "weakResectionSize": 100,
        "minNumberOfObservationsForTriangulation": 2, "minAngleForTriangulation": 3.0,
        "minAngleForLandmark": 2.0, "maxReprojectionError": 4.0, "maxTriangulationError": 8.0,
        "maxIterationCount": 50, "lockAllIntrinsics": False, "enableStructureRefinement": True,
        "enableObservationsWeighting": False, "lossParameter": 16.0,
        "minNbCamerasToRefinePrincipalPoint": 3, "useRigConstraint": True,
        "rigMinNbCamerasForCalibration": 20, "randomSeed": 5489, **level, "output": expanded,
        "outputViewsAndPoses": folder("SfMExpanding") / "cameras.sfm"}
    yield "SfMTransform", "sfmTransform", {
        "input": expanded, "method": "auto", "landmarksDescriberTypes": "sift,dspsift,akaze",
        "scale": 1.0, "applyScale": True, "applyRotation": True, "applyTranslation": True,
        "randomSeed": 5489, **level, "output": transformed,
        "outputViewsAndPoses": folder("SfMTransform") / "cameras.sfm"}
    yield "SfMColorizing", "sfmColorizing", {"input": transformed, **level, "output": colored}


def chain(side, images, out, links):
    """Runs the nodes and returns the seconds and peak memory of each."""
    shutil.rmtree(out, ignore_errors=True)
    costs = {}
    for node, program, arguments in nodes(images, out):
        (out / node).mkdir(parents=True)
        directory = INSTALL / "bin" if side == "upstream" else links
        command = [str(directory / f"aliceVision_{program}")]
        for name, value in arguments.items():
            command += [f"--{name}", str(value)]
        costs[node] = run(command, out / node / "log", ENVIRONMENT)
        print(f"{side:9}{node:24}{costs[node][0]:8.1f} s{costs[node][1]:8.0f} MB", flush=True)
    return costs


def final(out):
    """The colored scene at the end of a chain, as upstream reads it."""
    scene = out / "final.sfm"
    run([str(INSTALL / "bin/aliceVision_convertSfMFormat"), "--input",
         str(out / "SfMColorizing/sfmData.usda"), "--output", str(scene),
         "--describerTypes", "dspsift"], out / "convert.log", ENVIRONMENT)
    return scene


def by_image(path, poses):
    """The poses by image name: the port numbers views with a hash of its own."""
    views = json.loads(path.read_text())["views"]
    return {Path(v["path"]).name: poses[v["poseId"]] for v in views if v["poseId"] in poses}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--set", default="full", choices=["mini6", "full"])
    parser.add_argument("--side", default="both", choices=["upstream", "port", "both", "neither"],
                        help="which to run; neither only compares what is there")
    options = parser.parse_args()
    images = ROOT / "tmp/datasets/monstree" / options.set
    work = WORK / options.set
    links = WORK / "bin"
    links.mkdir(parents=True, exist_ok=True)
    for _, program, _ in nodes(images, work):
        link = links / f"aliceVision_{program}"
        link.unlink(missing_ok=True)
        link.symlink_to(PORT)

    sides = {"both": ["upstream", "port"], "neither": []}.get(options.side, [options.side])
    for side in sides:
        chain(side, images, work / side, links)

    if not all((work / side / "SfMColorizing/sfmData.usda").exists()
               for side in ("upstream", "port")):
        return
    scenes = {side: final(work / side) for side in ("upstream", "port")}
    found = {side: measures(scene) for side, scene in scenes.items()}
    print(f"\n{'':9}{'poses':>6}{'points':>8}{'observ.':>9}{'rms px':>8}{'scaled':>8}"
          f"{'focal':>9}{'cx':>8}{'cy':>8}{'k1':>9}")
    for side, m in found.items():
        print(f"{side:9}{len(m['poses']):6}{m['landmarks']:8}{m['observations']:9}{m['rms']:8.3f}"
              f"{m['rms scaled']:8.4f}{m['focal']:9.2f}{m['centre'][0]:8.1f}"
              f"{m['centre'][1]:8.1f}{m['k1']:9.5f}")
    a, b = (by_image(scenes[side], found[side]["poses"]) for side in ("upstream", "port"))
    moved, turned = apart(b, a)
    print(f"cameras, after the best similarity: {100 * moved:.4f} % of the scene's radius,"
          f" {turned:.3f} degrees")
    # sfmTransform has put both in the same frame, if nothing is wrong.
    shared = a.keys() & b.keys()
    print(f"cameras as written, largest distance: {max(dist(a[p][1], b[p][1]) for p in shared):.5f}")


def dist(a, b):
    return sum((x - y) ** 2 for x, y in zip(a, b)) ** 0.5


if __name__ == "__main__":
    main()
