#!/usr/bin/env python3
"""Compares the port's convertSfMFormat with the baseline's, on the reference reconstructions
and on generated scenes that cover what those lack.

Usage: python3 -I baseline/compare_convert.py    (after baseline/reference.sh and
`cargo build --release --bins --examples`)
"""
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UPSTREAM = ROOT / "tmp/baseline/install/bin/aliceVision_convertSfMFormat"
PORT = ROOT / "tmp/target/release/alicevision"
DUMP = ROOT / "tmp/target/release/examples/usd_dump"
WORK = ROOT / "tmp/compare"
# Numbers must be identical, except camera centres: upstream recomputes those from the rotation
# and translation when saving, while the port keeps what it read.
RECOMPUTED = re.compile(r"\.(poses\[\d+\]\.pose\.transform|rigs\[\d+\]\.subPoses\[\d+\]\.pose)"
                        r"\.center\[\d\]$")
CENTER_TOLERANCE = 1e-12
# USD stores a pose as a matrix, which upstream inverts as a general one when writing and when
# reading. The port transposes the rotation, which is exact.
FROM_USD = re.compile(r"\.(poses\[\d+\]\.pose\.transform|rigs\[\d+\]\.subPoses\[\d+\]\.pose)"
                      r"\.(center|rotation)\[\d\]$")
MATRICES = (".av:worldFromCamera", ".av:transform", ".xformOp:transform", ".av:secondRFirst")
# What the port stores and upstream loses.
PORT_ONLY = (".av:isPoseIndependant", ".av:distortionInitializationMode")
# The landmark arrays that hold observations.
OBSERVATIONS = re.compile(r"^/SfM/Landmarks\.av:(obs(?!Offsets)\w+|view\w+)$")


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


def differences(a, b, path="", recomputed=RECOMPUTED):
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(a.keys() | b.keys()):
            if key not in a or key not in b:
                yield f"{path}.{key} only in {'upstream' if key in a else 'the port'}"
            else:
                yield from differences(a[key], b[key], f"{path}.{key}", recomputed)
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for i, (x, y) in enumerate(zip(a, b)):
            yield from differences(x, y, f"{path}[{i}]", recomputed)
    elif a != b:
        try:
            error = abs(float(a) - float(b))
            if error == 0 or (recomputed.search(path) and error <= CENTER_TOLERANCE):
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


def as_upstream_writes(expected, actual):
    """The port's file without the differences that are intended."""
    actual = json.loads(json.dumps(actual))
    # Upstream drops ancestors even when everything is kept; the port does not.
    if "ancestors" not in expected:
        actual.pop("ancestors", None)
    # With --observations false upstream leaves the entry out, and then cannot read the file.
    for one, other in zip(expected.get("structure", []), actual.get("structure", [])):
        if "observations" not in one and other.get("observations") == "":
            del other["observations"]
    # Upstream turns a metadata key with a dot into nested objects, which it cannot read back;
    # the port writes the key as it is.
    for item in actual.get("views", []):
        entries = item.get("metadata") or {}
        for key in [k for k in entries if "." in k]:
            outer, inner = key.split(".", 1)
            entries.setdefault(outer, {})[inner] = entries.pop(key)
    return actual


def report(name, found):
    print(f"{'ok  ' if not found else 'DIFF'} {name}")
    for difference in found[:12]:
        print("       " + difference)
    return not found


def dump(path):
    """The composed stage, by prim and property."""
    run = subprocess.run([DUMP, path], capture_output=True, text=True)
    if run.returncode != 0:
        raise RuntimeError((run.stdout + run.stderr)[-600:])
    return {line.split(" ")[0]: line for line in run.stdout.splitlines()}


NUMBER = re.compile(r"-?(?:\d+(?:\.\d*)?(?:e-?\d+)?|inf)|NaN")


def close(a, b):
    x, y = NUMBER.findall(a), NUMBER.findall(b)
    return (NUMBER.sub("#", a) == NUMBER.sub("#", b) and len(x) == len(y)
            and all(abs(float(i) - float(j)) <= CENTER_TOLERANCE for i, j in zip(x, y)))


def stage_differences(upstream, port):
    a, b = dump(upstream), dump(port)
    for key in sorted(a.keys() | b.keys()):
        if key not in b:
            yield f"{key} only in upstream's"
        elif key not in a:
            dropped_by_upstream = key.startswith("/SfM/Ancestors/")
            if not (dropped_by_upstream or key.endswith(PORT_ONLY)):
                yield f"{key} only in the port's"
        elif a[key] != b[key] and not (key.endswith(MATRICES) and close(a[key], b[key])):
            yield f"{a[key][:150]}  |  port: {b[key][:150]}"


def upstream_reads(source, label, options):
    target = source.parent / f"{label}.sfm"
    convert(UPSTREAM, source, target, options)
    return json.loads(target.read_text())


def without_observations(options):
    off = {o for o, v in zip(options, options[1:]) if v.lower() in ("0", "false")}
    # With every part switched off, everything is written.
    parts = {f"--{p}" for p in ["views", "intrinsics", "extrinsics", "structure", "surveys",
                                "observations"]}
    return "--observations" in off and not parts <= off


def compare_usd(name, source, options, extension):
    directory = source.parent
    upstream, port = directory / f"upstream.{extension}", directory / f"port.{extension}"
    convert(UPSTREAM, source, upstream, options)
    convert(PORT, source, port, options)
    found = list(stage_differences(upstream, port))
    # Upstream's USD writer ignores --observations false. The port leaves them out.
    unobserved = without_observations(options)
    if unobserved:
        found = [d for d in found
                 if not (OBSERVATIONS.match(d.split(" ")[0]) or ".av:obsOffsets " in d)]
        written = dump(port)
        for key, line in written.items():
            if OBSERVATIONS.match(key) and "Vec([])" not in line and "viewObsOffsets" not in key:
                found.append(f"observations were written: {line[:100]}")
    binary = [file.read_bytes()[:8] == b"PXR-USDC" for file in [upstream, port]]
    if binary[0] != binary[1]:
        found.append(f"upstream writes {'binary' if binary[0] else 'text'}, the port does not")

    # Upstream reads the port's file as it reads its own.
    own = upstream_reads(upstream, "upstream_from_upstream", options)
    ported = upstream_reads(port, "upstream_from_port", options)
    if unobserved:
        for point in own.get("structure", []):
            point.pop("observations", None)
        for point in ported.get("structure", []):
            if point.pop("observations", ""):
                found.append("upstream reads observations from the port's file")
    found += [f"upstream reads: {d}" for d in differences(own, ported, recomputed=FROM_USD)]
    # The port reads upstream's file as upstream does.
    mine = directory / "port_from_upstream.sfm"
    convert(PORT, upstream, mine, options)
    actual = as_upstream_writes(own, json.loads(mine.read_text()))
    if unobserved:
        for point in actual.get("structure", []):
            point.pop("observations", None)
    # Upstream's USD reader gives an equidistant camera the focal length of x for both axes.
    # The port keeps both, which is checked against the input below.
    for one, other in zip(own.get("intrinsics", []), actual.get("intrinsics", [])):
        if one["type"] == "equidistant":
            for key in ["focalLength", "initialFocalLength", "pixelRatio"]:
                other[key] = one[key]
    found += [f"port reads: {d}" for d in differences(own, actual, recomputed=FROM_USD)]
    # What upstream loses survives the port alone.
    if "--imageWhiteList" not in options and "views" in own:
        again = directory / "port_from_port.sfm"
        convert(PORT, port, again, options)
        before, after = json.loads(source.read_text()), json.loads(again.read_text())
        for section, key, default in [("views", "isPoseIndependant", "true"),
                                      ("intrinsics", "distortionInitializationMode", "none")]:
            kept = [item.get(key, default) for item in after.get(section, [])]
            if kept and kept != [item.get(key, default) for item in before.get(section, [])]:
                found.append(f"{key} was not kept")
        by_id = {item["intrinsicId"]: item for item in before["intrinsics"]}
        for camera in after.get("intrinsics", []):
            for key in ["focalLength", "initialFocalLength", "pixelRatio"]:
                given = float(by_id[camera["intrinsicId"]][key])
                if not math.isclose(float(camera[key]), given, rel_tol=1e-12):
                    found.append(f"{key} of a {camera['type']} camera became {camera[key]}")
    return report(name, found)


def compare_usd_only(source, options):
    """What only USD holds: priors and uncertainty, which upstream keeps, and constraints and
    ancestors, which upstream's converter drops."""
    directory = source.parent
    start = directory / "start.usda"
    convert(UPSTREAM, source, start, options)
    text = start.read_text()

    def inside(scope, prims):
        nonlocal text
        pattern = re.compile(rf'(def Scope "{scope}"\s*\{{)')
        assert pattern.search(text), scope
        text = pattern.sub(lambda m: m.group(1) + prims, text, count=1)

    inside("RotationPriors", """
        def AvRotationPrior "rotationPrior_000000"
        {
            custom uint av:id = 0
            custom matrix3d av:secondRFirst = ( (0.8, 0.6, 0), (-0.6, 0.8, 0), (0, 0, 1) )
            custom uint av:viewFirst = 1
            custom uint av:viewSecond = 2
        }""")
    sides = "".join(f"""
            custom half av:observation{side}Depth = {depth}
            custom uint av:observation{side}FeatureId = {feature}
            custom half av:observation{side}Scale = {scale}
            custom float2 av:observation{side}XY = ({x}, 20.25)""" for side, depth, feature, scale, x
                    in [("First", -1, 7, 2.5, 10.5), ("Second", 12.5, 4294967295, 0.125, 11)])
    inside("Constraints2D", f"""
        def AvConstraint2D "constraint2D_000000"
        {{
            custom uchar av:descType = 13
            custom uint av:viewFirst = 1
            custom uint av:viewSecond = 2{sides}
        }}""")
    inside("ConstraintPoints", """
        def AvConstraintPoint "constraintPoint_000005"
        {
            custom uint av:id = 5
            custom uint av:landmarkId = 1
            custom float3 av:normal = (0, 0.6, 0.8)
            custom float3 av:point = (1.5, -2, 3)
        }""")
    zeros = "float[] av:uncertainty = [0, 0, 0, 0, 0, 0]"
    assert zeros in text
    text = text.replace(zeros, "float[] av:uncertainty = [0.1, 0.2, 0.3, 1.5, 2.5, 3.5]", 1)
    start.write_text(text)

    upstream, port = directory / "upstream.usda", directory / "port.usda"
    convert(UPSTREAM, start, upstream, options)
    convert(PORT, start, port, options)
    given, expected, actual = dump(start), dump(upstream), dump(port)
    found = []
    constraints = ("/SfM/Constraints2D/", "/SfM/ConstraintPoints/")
    for key in sorted(given.keys() | actual.keys()):
        if key.startswith(constraints) and given.get(key) != actual.get(key):
            found.append(f"constraint: {given.get(key)} | port: {actual.get(key)}")
    for key in sorted(expected.keys()):
        if (key.startswith("/SfM/RotationPriors/") or key.endswith(".av:uncertainty")):
            a, b = expected[key], actual.get(key, "")
            if a != b and not (key.endswith(MATRICES) and close(a, b)):
                found.append(f"{a} | port: {b}")
    assert any(k.startswith("/SfM/RotationPriors/") for k in expected), "upstream kept no prior"
    return report("priors, uncertainty and constraints, USD to USD", found)


def compare_moved_usd(source):
    """A USD scene in another directory must name the same folders."""
    target = source.parent / "sub" / "port.usda"
    target.parent.mkdir()
    options = ["--describerTypes", "sift,dspsift,akaze"]
    convert(PORT, source, target, options)
    back = upstream_reads(target, "from_moved", options)
    before = json.loads(source.read_text())
    found = []
    for key in ["featuresFolders", "matchesFolders"]:
        old = [os.path.realpath(os.path.normpath(source.parent / f)) for f in before[key]]
        new = [os.path.realpath(os.path.normpath(target.parent / f)) for f in back.get(key, [])]
        if old != new:
            found.append(f"{key}: {before[key]} became {back.get(key)}")
    return report("USD output in another directory", found)


def usd_scene():
    """The latest scene, with values that halves and floats cannot hold exactly."""
    content = scene((1, 2, 14))
    values = ["2.7182818", "1234.567", "1e-07", "70000", "1.0000001", "-1"]
    observations = [o for point in content["structure"] for o in point["observations"]]
    for i, observation in enumerate(observations):
        observation["scale"] = values[i % len(values)]
        observation["depth"] = values[(i + 1) % len(values)]
    # A sub-pose that is not known yet, so that its view has no camera.
    content["rigs"][0]["subPoses"].append(s({"status": "uninitialized", "pose": pose(0.9)}))
    content["views"].append(s(view(52, 100, poseId=500, rigId=7, subPoseId=2,
                                   isPoseIndependant=False)))
    return content


def compare(name, source, options):
    """Converts next to the input, where upstream's relative folders are right."""
    directory = source.parent
    upstream, port = directory / "upstream.sfm", directory / "port.sfm"
    convert(UPSTREAM, source, upstream, options)
    convert(PORT, source, port, options)
    expected, actual = json.loads(upstream.read_text()), json.loads(port.read_text())
    found = list(differences(expected, as_upstream_writes(expected, actual)))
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
    return report(name, found)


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


MERGE = ROOT / "tmp/baseline/install/bin/aliceVision_sfmMerge"
VERTEX = struct.Struct("<fffBBB")


def ply_parts(path):
    """The header lines and the vertices."""
    content = path.read_bytes()
    end = content.index(b"end_header\n") + len(b"end_header\n")
    header = [line.rstrip() for line in content[:end].decode().splitlines()]
    body = content[end:]
    if "format binary_little_endian 1.0" in header:
        return header, list(VERTEX.iter_unpack(body))
    rows = [line.split() for line in body.decode().splitlines()]
    return header, [(*map(float, r[:3]), *map(int, r[3:])) for r in rows]


def one_float_apart(a, b):
    bits = [struct.unpack("<i", struct.pack("<f", v))[0] for v in (a, b)]
    return abs(bits[0] - bits[1]) <= 1


def rounds_to(six_digits, value):
    """Whether `value`, a float, is what `six_digits`, rounded from a double, can stand for."""
    unit = 10 ** (math.floor(math.log10(abs(six_digits))) - 5) if six_digits else 0
    return abs(six_digits - value) <= unit / 2 + abs(value) * 2 ** -24


def vertex_differences(upstream, port, ascii_format):
    if len(upstream) != len(port):
        yield f"upstream writes {len(upstream)} vertices, the port {len(port)}"
        return
    for i, (a, b) in enumerate(zip(upstream, port)):
        camera = a[3:] == (0, 255, 0)
        if ascii_format:
            # Upstream writes six significant digits.
            same = all(rounds_to(x, y) or (camera and math.isclose(x, y, rel_tol=1e-5))
                       for x, y in zip(a[:3], b[:3]))
        else:
            # Upstream recomputes camera centres, which can change the last bit of a float.
            same = a[:3] == b[:3] or (camera and all(map(one_float_apart, a[:3], b[:3])))
        if not (same and a[3:] == b[3:]):
            yield f"vertex {i}: upstream {a}, port {b}"


def compare_ply(name, source, options):
    directory = source.parent
    found, written = [], {}
    for suffix in ["ply", "bin.ply"]:
        upstream, port = directory / f"upstream.{suffix}", directory / f"port.{suffix}"
        refused = []
        for program, target in [(UPSTREAM, upstream), (PORT, port)]:
            try:
                convert(program, source, target, options)
            except RuntimeError:
                refused.append("upstream" if program == UPSTREAM else "the port")
        if refused:
            if len(refused) == 1:
                found.append(f"only {refused[0]} refuses to write {suffix}")
            continue
        (header, a), (port_header, b) = ply_parts(upstream), ply_parts(port)
        if header != port_header:
            found.append(f"{suffix} headers differ: {header} and {port_header}")
        found += [f"{suffix} {d}" for d in vertex_differences(a, b, suffix == "ply")]
        written[suffix] = b
    if written:
        # The port's text holds the same floats as its binary file.
        exact = [(*(struct.unpack("<f", struct.pack("<f", v))[0] for v in row[:3]), *row[3:])
                 for row in written["ply"]]
        if exact != written["bin.ply"]:
            found.append("the port's text and binary files hold different values")
    return report(name, found)


def upstream_landmarks(path):
    """What upstream reads from a .ply file, by way of USD: its converter drops the points."""
    target = path.with_suffix(".upstream.usda")
    (path.parent / "empty.sfm").write_text('{"version": ["1", "2", "14"]}')
    run = subprocess.run([MERGE, "--inputs", path.parent / "empty.sfm", path, "-o", target],
                         capture_output=True, text=True,
                         env={"ALICEVISION_ROOT": str(ROOT / "tmp/baseline/install")})
    if run.returncode != 0:
        raise RuntimeError((run.stdout + run.stderr)[-600:])
    return dump(target)


def colors(stage):
    line = stage["/SfM/Landmarks.primvars:displayColor"].split("= ")[1]
    return [round(float(v) * 255) for v in re.findall(r"[xyz]: ([-0-9.e]+)", line)]


def compare_read(name, path, out_of_range=None):
    """Reads a .ply file with both, and compares the points as USD holds them. With colours
    `out_of_range`, the two must give what is listed for each instead."""
    theirs = upstream_landmarks(path)
    target = path.with_suffix(".port.usda")
    convert(PORT, path, target, [])
    ours = dump(target)
    found = []
    for attribute in ["points", "primvars:displayColor", "av:ids", "av:descType"]:
        key = f"/SfM/Landmarks.{attribute}"
        a, b = theirs.get(key), ours.get(key)
        if attribute == "av:descType":
            # Upstream leaves the type uninitialised (1), which .sfm cannot name.
            a = a and a.replace("UcharVec", "#").replace("1", "0").replace("#", "UcharVec")
        if out_of_range and attribute == "primvars:displayColor":
            got = (colors(theirs), colors(ours))
            if got != out_of_range:
                found.append(f"colours: upstream and port gave {got}, not {out_of_range}")
        elif a != b:
            found.append(f"{attribute}: upstream {str(a)[-200:]} | port {str(b)[-200:]}")
    return report(name, found)


XYZ = [("float", "x"), ("float", "y"), ("float", "z")]


def ply_text(properties, rows, extra=""):
    declared = "".join(f"property {kind} {name}\n" for kind, name in properties)
    return (f"ply\nformat ascii 1.0\nelement vertex {len(rows)}\n{declared}{extra}end_header\n"
            + "".join(f"{row}\n" for row in rows))


def channels(kind, names=("red", "green", "blue")):
    return XYZ + [(kind, name) for name in names]


def ply_inputs(directory):
    """Files that exercise the reader. The name, the content and what may differ."""
    points = ["0 1 2 0 1 2", "3 4 5 127 128 129", "6 7 8 253 254 255"]
    files = {
        "cloud": ply_text(channels("uchar"), points),
        "every byte": ply_text(channels("uchar"), [f"1 2 3 {i} {i} {i}" for i in range(256)]),
        "mesh": ply_text(channels("uchar"), points,
                         "element face 1\nproperty list uchar int vertex_indices\n") + "3 0 1 2\n",
        "no colour": ply_text([("double", a) for a in "xyz"], ["0.5 0.25 -2", "1e10 -2 3"]),
        "short names": ply_text(channels("uchar", "rgb"), ["0 0 0 1 2 3"]),
        "capitalised names": ply_text(channels("uchar", ("Red", "Green", "Blue")),
                                      ["0 0 0 1 2 3"]),
        "one channel": ply_text(channels("uchar", ("green",)), ["0 0 0 9"]),
        "float colour": ply_text(channels("float"), ["0 0 0 0.5 1 0"]),
        "ushort colour": ply_text(channels("ushort"), ["0 0 0 0 32768 65535",
                                                       "0 0 0 257 514 51400"]),
        "uint colour": ply_text(channels("uint"), ["0 0 0 0 32768 65535"]),
        "short colour": ply_text(channels("short"), ["0 0 0 -32768 0 32767"]),
        "int colour": ply_text(channels("int"), ["0 0 0 -1 0 100"]),
        "colour out of range": ply_text(channels("double"), ["0 0 0 0.25 1.5 -1"]),
        "integer coordinates": ply_text([("int", a) for a in "xyz"], ["1 -2 3"]),
    }
    for name, content in files.items():
        path = directory / f"{name.replace(' ', '_')}.ply"
        path.write_text(content)
        yield name, path
    header = ("ply\nformat binary_big_endian 1.0\ncomment c\nelement vertex 1\n"
              + "".join(f"property {k} {n}\n" for k, n in channels("uchar"))
              + "property uchar alpha\nend_header\n")
    path = directory / "big_endian.ply"
    path.write_bytes(header.encode() + struct.pack(">fffBBBB", 1.5, 2.5, -3.5, 10, 20, 30, 40))
    yield "big endian", path


def ply_cases(everything):
    rich = usd_scene()
    off = lambda *parts: [a for part in parts for a in (f"--{part}", "false")]
    cases = [
        ("ply", rich, everything),
        ("ply, no structure", rich, everything + off("structure")),
        ("ply, no extrinsics", rich, everything + off("extrinsics")),
        ("ply, neither", rich, everything + off("structure", "extrinsics")),
        ("ply, without views and intrinsics", rich, everything + off("views", "intrinsics")),
        ("ply, no describer types", rich, []),
    ]
    references = sorted((ROOT / "tmp/baseline/reference").glob("*/sfm.sfm"))
    cases += [(f"ply, reference {r.parent.name}", r, ["--describerTypes", "sift"])
              for r in references]

    results = []

    def run(check, name):
        try:
            results.append(check())
        except (RuntimeError, KeyError, ValueError) as error:
            print(f"FAIL {name}\n{error}")
            results.append(False)

    for number, (name, content, options) in enumerate(cases):
        directory = WORK / "ply" / str(number)
        directory.mkdir(parents=True)
        if isinstance(content, Path):
            shutil.copy(content, directory / "in.sfm")
        else:
            (directory / "in.sfm").write_text(json.dumps(content, indent=4))
        run(lambda: compare_ply(name, directory / "in.sfm", options), name)

    directory = WORK / "ply" / "read"
    directory.mkdir()
    for name, path in ply_inputs(directory):
        # Upstream lets colours out of range wrap around; the port clamps them.
        wraps = ([63, 126, 1], [63, 255, 0]) if name == "colour out of range" else None
        run(lambda: compare_read(f"read ply, {name}", path, wraps), name)
    # What upstream writes, both read the same.
    for source in sorted((WORK / "ply" / "0").glob("upstream*.ply")):
        path = directory / f"written_{source.name}"
        shutil.copy(source, path)
        run(lambda: compare_read(f"read ply, upstream's {source.name}", path), source.name)
    return results


PARTS = ["views", "intrinsics", "extrinsics", "structure", "surveys", "observations"]
NO_POSE = "1 0 0 0 1 0 0 0 1 0 0 0 ".split()


def switched_off(options):
    off = {o[2:] for o, v in zip(options, options[1:]) if v.lower() in ("0", "false")}
    # With every part switched off, everything is written.
    return set() if off >= set(PARTS) else off


def baf_sections(path):
    """The lines for intrinsics, views and landmarks, split into their values."""
    lines = path.read_text().split("\n")
    assert lines.pop() == "", "no final newline"
    counts, rows = [int(n) for n in lines[:3]], lines[3:]
    assert len(rows) == sum(counts), f"{counts} declared, {len(rows)} lines"
    assert all(row.endswith(" ") for row in rows), "upstream ends each value with a space"
    sections = []
    for count in counts:
        sections.append([row.split() for row in rows[:count]])
        rows = rows[count:]
    return sections


def same_values(upstream, port):
    """Upstream writes six significant digits; camera centres it also recomputes."""
    return len(upstream) == len(port) and all(
        a == b or rounds_to(float(a), float(b)) or math.isclose(float(a), float(b), abs_tol=1e-12)
        for a, b in zip(upstream, port))


def upstream_camera(source, view, options):
    """The rotation, column by column, and centre of a view, from upstream's USD camera."""
    target = source.parent / "cameras.usda"
    convert(UPSTREAM, source, target, options)
    line = dump(target)[f"/Cameras/camera_{view:06}.xformOp:transform"]
    m = [float(x) for x in NUMBER.findall(line.split("Mat4d(")[1])]
    sign = [1.0, -1.0, -1.0]
    rotation = [sign[r] * sign[c] * m[r * 4 + c] for c in range(3) for r in range(3)]
    return rotation + [sign[i] * m[12 + i] for i in range(3)]


def compare_baf(name, source, options):
    directory = source.parent
    upstream, port = directory / "upstream.baf", directory / "port.baf"
    convert(UPSTREAM, source, upstream, options)
    convert(PORT, source, port, options)
    intrinsics, views, landmarks = baf_sections(upstream)
    # Upstream names the list after its temporary file.
    [list_file] = directory.glob("upstream.*_imgList.txt")
    images = list_file.read_text().splitlines()

    # Upstream ignores which parts are selected; the port does not.
    off = switched_off(options)
    if "intrinsics" in off:
        intrinsics = []
    if "views" in off:
        views, images = [], []
    if "extrinsics" in off:
        views = [NO_POSE for _ in views]
    if "structure" in off:
        landmarks = []
    if "observations" in off:
        landmarks = [row[:3] + ["0"] for row in landmarks]

    found = []
    written = baf_sections(port)
    # Upstream gives a view that depends on its rig the pose of the rig, not its own.
    content = json.loads(source.read_text())
    dependent = []
    if not off & {"views", "extrinsics"}:
        # The image list has the kept views in order; a generated path carries its view's ID.
        order = [int(n) for n in re.findall(r"IMG_(\d+)", "\n".join(images))]
        statuses = {r["rigId"]: [p["status"] for p in r["subPoses"]]
                    for r in content.get("rigs") or []}
        for v in content["views"]:
            if (v.get("isPoseIndependant") == "false"
                    and statuses[v["rigId"]][int(v["subPoseId"])] != "uninitialized"
                    and int(v["viewId"]) in order):
                dependent.append((order.index(int(v["viewId"])), int(v["viewId"])))
    if content.get("rigs") and not off & {"views", "extrinsics"}:
        assert dependent, "no dependent rig view was checked"
    for row, view_id in dependent:
        expected = upstream_camera(source, view_id, ["--describerTypes", "sift"])
        got = [float(x) for x in written[1][row]]
        if not all(math.isclose(a, b, abs_tol=1e-12) for a, b in zip(expected, got)):
            found.append(f"view {view_id}: its camera is {expected}, the port wrote {got}")
        if same_values(views[row], written[1][row]):
            found.append(f"view {view_id}: upstream wrote the same pose as the port")
        views[row] = written[1][row]

    for section, a, b in zip(["intrinsics", "views", "landmarks"],
                             [intrinsics, views, landmarks], written):
        if len(a) != len(b):
            found.append(f"{section}: upstream has {len(a)} lines, the port {len(b)}")
        found += [f"{section}[{i}]: upstream {x}, port {y}"
                  for i, (x, y) in enumerate(zip(a, b)) if not same_values(x, y)]
    ported = (directory / "port_imgList.txt").read_text().splitlines()
    if ported != images:
        found.append(f"image list: upstream {images[:3]}, port {ported[:3]}")
    return report(name, found)


def baf_cases(everything):
    content = usd_scene()
    unposed = s(view(53, 100))
    del unposed["poseId"]
    content["views"].append(unposed)
    off = lambda *parts: [a for part in parts for a in (f"--{part}", "false")]
    cases = [("baf", content, everything), ("baf, no describer types", content, []),
             ("baf, white list", content,
              everything + ["--imageWhiteList", "IMG_0002", "3", "*/IMG_005#.jpg"]),
             ("baf, nothing selected", content, everything + off(*PARTS))]
    cases += [(f"baf, without {part}", content, everything + off(part))
              for part in ["views", "intrinsics", "extrinsics", "structure", "observations"]]
    references = sorted((ROOT / "tmp/baseline/reference").glob("*/sfm.sfm"))
    cases += [(f"baf, reference {r.parent.name}", r, ["--describerTypes", "sift"])
              for r in references]

    results = []
    for number, (name, scene_or_file, options) in enumerate(cases):
        directory = WORK / "baf" / str(number)
        directory.mkdir(parents=True)
        if isinstance(scene_or_file, Path):
            shutil.copy(scene_or_file, directory / "in.sfm")
        else:
            (directory / "in.sfm").write_text(json.dumps(scene_or_file, indent=4))
        try:
            results.append(compare_baf(name, directory / "in.sfm", options))
        except (RuntimeError, AssertionError, KeyError, ValueError) as error:
            print(f"FAIL {name}\n{error!r}")
            results.append(False)
    return results


def png(width, height):
    """A black greyscale image."""
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))
    header = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)
    rows = (b"\0" + bytes(width)) * height
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows))
            + chunk(b"IEND", b""))


def gt_camera(number):
    """A calibration, a camera to world rotation and a centre."""
    a, b = 0.1 + 0.4 * number, 0.3 * number - 0.5
    ca, sa, cb, sb = math.cos(a), math.sin(a), math.cos(b), math.sin(b)
    calibration = [[2000.0 + number, 0.0, 33.5], [0.0, 2100.0, 19.25], [0.0, 0.0, 1.0]]
    rotation = [[ca, -sa * cb, sa * sb], [sa, ca * cb, -ca * sb], [0.0, sb, cb]]
    return calibration, rotation, [1.0 + number, -2.5, 3.0]


def camera_text(number, width, height, extra=()):
    calibration, rotation, center = gt_camera(number)
    rows = [*calibration, [0, 0, 0], *rotation, center, [width, height], *extra]
    return "".join(" ".join(map(repr, row)) + "\n" for row in rows)


def camera_matrix(number, scale):
    """The same camera as a projection matrix, column by column."""
    calibration, rotation, center = gt_camera(number)
    to_camera = [[rotation[j][i] for j in range(3)] for i in range(3)]
    pose = [[*row, -sum(r * c for r, c in zip(row, center))] for row in to_camera]
    matrix = [[sum(calibration[i][k] * pose[k][j] for k in range(3)) for j in range(4)]
              for i in range(3)]
    return struct.pack("<12d", *[scale * matrix[i][j] for j in range(4) for i in range(3)])


def dataset(directory, images, files):
    (directory / "images").mkdir(parents=True)
    (directory / "gt_dense_cameras").mkdir()
    for name, content in images.items():
        (directory / "images" / name).write_bytes(content)
    for name, content in files.items():
        data = content if isinstance(content, bytes) else content.encode()
        (directory / "gt_dense_cameras" / name).write_bytes(data)
    return directory


def read_gt(program, directory):
    target = directory.parent / f"{directory.name}_{'port' if program == PORT else 'upstream'}.sfm"
    convert(program, directory, target, [])
    content = json.loads(target.read_text())
    # What only OpenImageIO derives from an image is not ported.
    unported = ("ICCProfile", "jpeg:", "oiio:", "png:")
    for item in content.get("views", []):
        metadata = {k: v for k, v in (item.pop("metadata", None) or {}).items()
                    if not k.startswith(unported)}
        if metadata:
            item["metadata"] = metadata
    return content


def rounded(value):
    if isinstance(value, dict):
        return {k: rounded(v) for k, v in value.items()}
    if isinstance(value, list):
        return [rounded(v) for v in value]
    try:
        return str(round(float(value), 7) + 0.0)
    except ValueError:
        return value


def gt_cases():
    work = WORK / "gt"
    # Unsorted, to see that both take the files in the same order.
    names = ["0007.png", "0002.png", "IMG_0005.png"]
    images = {name: png(64, 40) for name in names}
    cameras = {f"{name}.camera": camera_text(i, 64, 40) for i, name in enumerate(names)}
    matrices = {f"{name}.bin": camera_matrix(i, [1.0, 2.5, -0.5][i])
                for i, name in enumerate(names)}
    same_size = dataset(work / "camera_files", images, cameras)
    other_size = dataset(work / "other_size", images, {
        f"{name}.camera": camera_text(i, 3072, 2048, [[1]] if i == 0 else [])
        for i, name in enumerate(names)})
    photos = sorted((ROOT / "tmp/datasets/monstree/mini3").glob("*.JPG"))
    photographs = dataset(work / "photographs", {p.name: p.read_bytes() for p in photos},
                          {f"{p.name}.camera": camera_text(i, 4032, 3024)
                           for i, p in enumerate(photos)})

    results = []
    for name, directory in [("ground truth", same_size),
                            ("ground truth, calibration for another size", other_size),
                            ("ground truth, photographs", photographs)]:
        try:
            expected, actual = read_gt(UPSTREAM, directory), read_gt(PORT, directory)
            results.append(report(name, list(differences(expected, actual))))
        except RuntimeError as error:
            print(f"FAIL {name}\n{error}")
            results.append(False)

    # Upstream misreads projection matrices, so its reading of the same cameras is the reference.
    try:
        both = dataset(work / "matrices", images, {**matrices, **cameras})
        expected, actual = read_gt(UPSTREAM, same_size), read_gt(PORT, both)
        for item in expected["views"]:
            item["path"] = item["path"].replace("/camera_files/", "/matrices/")
        found = list(differences(rounded(expected), rounded(actual)))
        results.append(report("ground truth, projection matrices", found))

        relative = os.path.relpath(same_size)
        convert(PORT, relative, work / "relative.sfm", [])
        paths = [v["path"] for v in json.loads((work / "relative.sfm").read_text())["views"]]
        found = [p for p in paths if not os.path.isabs(p) or not os.path.exists(p)]
        results.append(report("ground truth, given by a relative path", found))
    except RuntimeError as error:
        print(f"FAIL ground truth\n{error}")
        results.append(False)
    return results


def usd_cases(everything):
    rich = usd_scene()
    without_rigs = dict(rich, rigs="", views=[v for v in rich["views"] if "rigId" not in v])
    nothing = [a for part in ["views", "intrinsics", "extrinsics", "structure", "surveys",
                              "observations"] for a in (f"--{part}", "false")]
    cases = [
        ("usda", rich, everything, "usda"),
        ("usdc", rich, everything, "usdc"),
        ("usd", rich, everything, "usd"),
        ("usda, no describer types", rich, [], "usda"),
        ("usda, cameras only", rich, everything + ["--structure", "False"], "usda"),
        ("usda, no extrinsics", without_rigs, everything + ["--extrinsics", "False"], "usda"),
        ("usda, without observations", rich,
         ["--describerTypes", "sift", "--observations", "0"], "usda"),
        ("usda, nothing selected", rich, everything + nothing, "usda"),
        ("usda, white list", rich, everything + ["--imageWhiteList", "IMG_0002", "3"], "usda"),
    ]
    references = sorted((ROOT / "tmp/baseline/reference").glob("*/sfm.sfm"))
    cases += [(f"usda, reference {r.parent.name}", r, ["--describerTypes", "sift"], "usda")
              for r in references]

    results = []
    for number, (name, content, options, extension) in enumerate(cases):
        directory = WORK / "usd" / str(number)
        directory.mkdir(parents=True)
        if isinstance(content, Path):
            shutil.copy(content, directory / "in.sfm")
        else:
            (directory / "in.sfm").write_text(json.dumps(content, indent=4))
        try:
            results.append(compare_usd(name, directory / "in.sfm", options, extension))
        except RuntimeError as error:
            print(f"FAIL {name}\n{error}")
            results.append(False)
    first = WORK / "usd" / "0" / "in.sfm"
    directory = WORK / "usd" / "only"
    directory.mkdir()
    shutil.copy(first, directory / "in.sfm")
    for check in [lambda: compare_usd_only(directory / "in.sfm", everything),
                  lambda: compare_moved_usd(first)]:
        try:
            results.append(check())
        except RuntimeError as error:
            print(f"FAIL\n{error}")
            results.append(False)
    return results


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
    results += usd_cases(everything)
    results += ply_cases(everything)
    results += baf_cases(everything)
    results += gt_cases()
    print(f"{sum(results)} of {len(results)} cases agree")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
