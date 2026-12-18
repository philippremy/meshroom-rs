#!/usr/bin/env python3
"""Compares the port's convertSfMFormat with the baseline's, on the reference reconstructions
and on generated scenes that cover what those lack.

Usage: python3 -I baseline/compare_convert.py    (after baseline/reference.sh and
`cargo build --release`)
"""
import json
import math
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UPSTREAM = ROOT / "tmp/baseline/install/bin/aliceVision_convertSfMFormat"
PORT = ROOT / "tmp/target/release/alicevision"
WORK = ROOT / "tmp/compare"
# Numbers must be identical, except camera centres: upstream recomputes those from the rotation
# and translation when saving, while the port keeps what it read.
RECOMPUTED = re.compile(r"\.(poses\[\d+\]\.pose\.transform|rigs\[\d+\]\.subPoses\[\d+\]\.pose)"
                        r"\.center\[\d\]$")
CENTER_TOLERANCE = 1e-12


def s(value):
    """Boost writes every scalar as a string and an empty container as ""."""
    if isinstance(value, dict):
        return {k: s(v) for k, v in value.items()} if value else ""
    if isinstance(value, list):
        return [s(v) for v in value] if value else ""
    if isinstance(value, bool):
        return "true" if value else "false"
    return str(value)


DISTORTION_PARAMS = {"none": 0, "radialk1": 1, "radialk3": 3, "radialk3pt": 3, "brown": 5,
                     "fisheye": 4, "fisheye1": 1}
UNDISTORTION_PARAMS = {"none": 0, "radialk3": 3, "3deanamorphic4": 13, "3declassicld": 5,
                       "3deradial4": 8}
# The single type name used before 1.2.8, and what it stands for.
LEGACY = {"pinhole": ("pinhole", "none", "none"), "radial1": ("pinhole", "radialk1", "none"),
          "radial3": ("pinhole", "radialk3", "none"), "brown": ("pinhole", "brown", "none"),
          "fisheye4": ("pinhole", "fisheye", "none"), "fisheye1": ("pinhole", "fisheye1", "none"),
          "3deanamorphic4": ("pinhole", "none", "3deanamorphic4"),
          "equidistant": ("equidistant", "none", "none"),
          "equidistant_r3": ("equidistant", "radialk3pt", "none")}


def params(count):
    return [0.0137 * (i + 1) - 0.02 for i in range(count)]


def intrinsic(number, version, model, distortion, undistortion, legacy_name=None):
    camera = {
        "intrinsicId": number, "width": 6000, "height": 4000, "sensorWidth": 23.5,
        "sensorHeight": 15.6, "serialNumber": f"serial/{number}", "type": legacy_name or model,
        "initializationMode": "estimated", "principalPoint": [12.5, -7.25],
        "distortionParams": params(DISTORTION_PARAMS[distortion]),
        "undistortionParams": params(UNDISTORTION_PARAMS[undistortion]),
        "undistortionOffset": [3.5, -1.5], "locked": number % 2 == 0,
    }
    if version >= (1, 2, 8):
        camera.update(distortionType=distortion, undistortionType=undistortion)
    if version >= (1, 2, 2):
        camera.update(initialFocalLength=29.3, focalLength=31.7, pixelRatio=1.3,
                      pixelRatioLocked=False)
    else:
        focal = 5100.5 if version < (1, 2, 0) else [5100.5, 4999.25]
        camera.update(pxFocalLength=focal, pxInitialFocalLength=5000.75)
    if version >= (1, 2, 10):
        camera.update(offsetLocked=True, scaleLocked=False, distortionLocked=True,
                      distortionInitializationMode="calibrated")
    if undistortion != "none":
        camera.update(isLocked=False, undistortionDiagonal=3601.25, pixelAspectRatio=1.8,
                      isDesqueezed=number % 2 == 0)
    if model == "equidistant":
        camera.update(fisheyeCircleCenterX=3001.5, fisheyeCircleCenterY=1999.5,
                      fisheyeCircleRadius=1900.25)
    return camera


def pose(angle):
    c, sn = math.cos(angle), math.sin(angle)
    return {"rotation": [c, sn, 0.0, -sn, c, 0.0, 0.0, 0.0, 1.0],
            "center": [1.25 * angle, -0.5, 3.0 + angle]}


def view(number, camera, **extra):
    return {"viewId": number, "intrinsicId": camera, "poseId": number,
            "path": f"/nonexistent/IMG_{number:04}.jpg", "width": 6000, "height": 4000,
            "metadata": {"Exif:Make": "Maker é", "Exif:Model": 'a "b" \\ c',
                         "smpte.TimeCode": "1"}, **extra}


def landmark(number, views, describer, **extra):
    return {"landmarkId": number, "descType": describer, "color": [0, 127, 255],
            "X": [0.1 * number, -2.5, 1.0 / 3.0], "isParallaxRobust": number % 2 == 0,
            "observations": [{"observationId": v, "featureId": 10 * number + v,
                              "x": [100.5 + v, 200.25], "scale": 1.5, "depth": -1.0}
                             for v in views], **extra}


def scene(version):
    """A scene in the given version of the format."""
    cameras = []
    if version >= (1, 2, 8):
        for distortion in DISTORTION_PARAMS:
            cameras.append(("pinhole", distortion, "none"))
        for undistortion in list(UNDISTORTION_PARAMS)[1:]:
            cameras.append(("pinhole", "none", undistortion))
        cameras += [("equidistant", "none", "none"), ("equidistant", "radialk3pt", "none"),
                    ("equirectangular", "none", "none")]
        cameras = [(*c, None) for c in cameras]
    else:
        cameras = [(*models, name) for name, models in LEGACY.items()]
    intrinsics = [intrinsic(100 + i, version, *c) for i, c in enumerate(cameras)]
    views = [view(i + 1, c["intrinsicId"]) for i, c in enumerate(intrinsics)]
    views[0].update(ancestors=[900], frameId=3, resectionId=0, imageGroupId=40)
    first = intrinsics[0]["intrinsicId"]
    views += [view(50, first, poseId=500, rigId=7, subPoseId=0),
              view(51, first, poseId=500, rigId=7, subPoseId=1, isPoseIndependant=False)]
    poses = [{"poseId": p, "pose": {"transform": pose(0.1 * i), "locked": i == 1,
                                    "rotationOnly": False, "removable": True}}
             for i, p in enumerate([v["poseId"] for v in views[:-2]] + [500])]
    return s({
        "version": list(version),
        "featuresFolders": ["features", "../other"],
        "matchesFolders": ["matches"],
        "views": views,
        "imageGroups": [{"imageGroupId": 40, "imageGroupType": "ImageSequence"}],
        "ancestors": {"900": {"ancestorId": 900, "path": "/nonexistent/raw.dng", "width": 6016,
                              "height": 4016, "metadata": {"a": "b"}}},
        "intrinsics": intrinsics,
        "poses": poses,
        "rigs": [{"rigId": 7, "subPoses": [{"status": "constant", "pose": pose(0.3)},
                                           {"status": "estimated", "pose": pose(0.7)}]}],
        "structure": [landmark(1, [1, 2], "sift", referenceViewIndex=2),
                      landmark(2, [2, 3], "dspsift"), landmark(3, [1], "akaze")],
        "surveys": [{"viewId": 1, "points": [{"X": 1.5, "Y": 2.5, "Z": -3.0, "u": 10.0,
                                              "v": 20.0, "ru": 0.25, "rv": -0.25}]}],
    })


def differences(a, b, path=""):
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(a.keys() | b.keys()):
            if key not in a or key not in b:
                yield f"{path}.{key} only in {'upstream' if key in a else 'the port'}"
            else:
                yield from differences(a[key], b[key], f"{path}.{key}")
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for i, (x, y) in enumerate(zip(a, b)):
            yield from differences(x, y, f"{path}[{i}]")
    elif a != b:
        try:
            error = abs(float(a) - float(b))
            if error == 0 or (RECOMPUTED.search(path) and error <= CENTER_TOLERANCE):
                return
        except (TypeError, ValueError):
            pass
        yield f"{path}: upstream {a!r:.80}, port {b!r:.80}"


def convert(program, source, target, options):
    command = [program, *(["convertSfMFormat"] if program == PORT else [])]
    command += ["--input", source, "--output", target, *options]
    run = subprocess.run(command, capture_output=True, text=True,
                         env={"ALICEVISION_ROOT": str(ROOT / "tmp/baseline/install")})
    if run.returncode != 0:
        raise RuntimeError((run.stdout + run.stderr)[-600:])


def compare(name, source, options):
    """Converts next to the input, where upstream's relative folders are right."""
    directory = source.parent
    upstream, port = directory / "upstream.sfm", directory / "port.sfm"
    convert(UPSTREAM, source, upstream, options)
    convert(PORT, source, port, options)
    expected, actual = json.loads(upstream.read_text()), json.loads(port.read_text())
    # Upstream drops ancestors even when everything is kept; the port does not.
    if "ancestors" not in expected:
        actual.pop("ancestors", None)
    # With --observations false upstream leaves the entry out, and then cannot read the file.
    for one, other in zip(expected.get("structure", []), actual.get("structure", [])):
        if "observations" not in one and other.get("observations") == "":
            del other["observations"]
    # Upstream turns a metadata key with a dot into nested objects, which it cannot read back;
    # the port writes the key as it is.
    actual_for_upstream = json.loads(json.dumps(actual))
    for item in actual_for_upstream.get("views", []):
        entries = item.get("metadata") or {}
        for key in [k for k in entries if "." in k]:
            outer, inner = key.split(".", 1)
            entries.setdefault(outer, {})[inner] = entries.pop(key)
    found = list(differences(expected, actual_for_upstream))
    # Upstream must read the port's files as it reads its own. Both sides go through upstream
    # once more, because each pass can move a focal length by one bit.
    own = json.loads(upstream.read_text())
    for landmark_entry in own.get("structure", []):
        landmark_entry.setdefault("observations", "")  # See above.
    upstream.write_text(json.dumps(own))
    twice = []
    for source_file in [upstream, port]:
        again = directory / f"upstream_from_{source_file.stem}.sfm"
        convert(UPSTREAM, source_file, again, options)
        twice.append(json.loads(again.read_text()))
    # The dotted metadata key: upstream has lost its value from its own file, not from the port's.
    for one, other in zip(twice[0].get("views", []), twice[1].get("views", [])):
        lost, kept = one.get("metadata", {}), other.get("metadata", {})
        if lost.get("smpte") == "" and kept.get("smpte") == {"TimeCode": "1"}:
            del lost["smpte"], kept["smpte"]
    found += [f"reread: {d}" for d in differences(*twice)]
    print(f"{'ok  ' if not found else 'DIFF'} {name}")
    for difference in found[:12]:
        print("       " + difference)
    return not found


def compare_moved(source):
    """Writes into another directory, as Meshroom does. The folders must still be the same."""
    target = source.parent / "sub" / "port.sfm"
    target.parent.mkdir()
    convert(PORT, source, target, ["--describerTypes", "sift"])
    before, after = json.loads(source.read_text()), json.loads(target.read_text())
    found = []
    for key in ["featuresFolders", "matchesFolders"]:
        old = [os.path.normpath(source.parent / folder) for folder in before[key]]
        new = [os.path.normpath(target.parent / folder) for folder in after[key]]
        if [os.path.realpath(f) for f in old] != [os.path.realpath(f) for f in new]:
            found.append(f"{key}: {before[key]} became {after[key]}")
    print(f"{'ok  ' if not found else 'DIFF'} output in another directory")
    for difference in found:
        print("       " + difference)
    return not found


def main():
    shutil.rmtree(WORK, ignore_errors=True)
    everything = ["--describerTypes", "sift,dspsift,akaze"]
    cases = []
    for version in [(1, 0, 0), (1, 2, 0), (1, 2, 1), (1, 2, 4), (1, 2, 6), (1, 2, 8),
                    (1, 2, 9), (1, 2, 10), (1, 2, 14)]:
        name = ".".join(map(str, version))
        cases.append((f"generated {name}", scene(version), everything))
    latest = scene((1, 2, 14))
    for name, options in [
        ("no describer types", []),
        ("one describer type", ["--describerTypes", "dspsift"]),
        ("cameras only", everything + ["--structure", "False"]),
        ("without observations", ["--describerTypes", "sift", "--observations", "0",
                                  "--surveys", "False"]),
        ("nothing selected", everything + [a for part in ["views", "intrinsics", "extrinsics",
                                           "structure", "surveys", "observations"]
                                           for a in (f"--{part}", "false")]),
        ("white list", everything + ["--imageWhiteList", "IMG_0002", "3",
                                     "*/IMG_005#.jpg"]),
    ]:
        cases.append((name, latest, options))

    results = []
    for number, (name, content, options) in enumerate(cases):
        directory = WORK / str(number)
        directory.mkdir(parents=True)
        (directory / "in.sfm").write_text(json.dumps(content, indent=4))
        try:
            results.append(compare(name, directory / "in.sfm", options))
        except RuntimeError as error:
            print(f"FAIL {name}\n{error}")
            results.append(False)
    for reference in sorted((ROOT / "tmp/baseline/reference").glob("*/sfm.sfm")):
        directory = WORK / reference.parent.name
        directory.mkdir(parents=True)
        shutil.copy(reference, directory / "in.sfm")
        results.append(compare(f"reference {reference.parent.name}", directory / "in.sfm",
                               ["--describerTypes", "sift"]))
    results.append(compare_moved(WORK / "0" / "in.sfm"))
    print(f"{sum(results)} of {len(results)} cases agree")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
