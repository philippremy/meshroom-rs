#!/usr/bin/env python3
"""Compares the port's featureExtraction with the baseline's, feature by feature.

Features are matched as (.feat line, descriptor) pairs, since upstream orders features with
equal sort keys arbitrarily. Where such a tie reaches a limit, the two keep different
orientations of one point; those are counted as ties.

Upstream also keeps SIFT features on the last row of their octave, for which VLFeat makes
no descriptor, with another feature's one. The port drops them.

Upstream's output is kept between runs. Usage: python3 -I baseline/compare_features.py
[case...]   (after baseline/reference.sh and `cargo build --release --bins`)
"""
import collections
import json
import os
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INSTALL = ROOT / "tmp/baseline/install"
PORT = ROOT / "tmp/target/release/alicevision"
PHOTOS = ROOT / "tmp/datasets/monstree/mini3"
FULL = ROOT / "tmp/baseline/reference/mini3/cameraInit.sfm"
WORK = ROOT / "tmp/compare_features"

# Crops small enough (up to 3000x2000) to be enlarged for extraction.
CROP_WIDTH, CROP_HEIGHT = 1600, 1200
CROPS = [("IMG_1024.JPG", 900, 1000), ("IMG_1025.JPG", 1300, 800)]

LOW = ["-p", "low"]
DSP = ["-d", "dspsift"]


def contrast(name):
    return ["--contrastFiltering", name]


# name -> (input, options). MASKS stands for the folder of generated masks.
CASES = {
    "full": ("full", []),
    "full-dsp": ("full", DSP + contrast("GridSort")),
    "static": ("small", []),
    "low": ("small", LOW),
    "float": ("small", ["-d", "sift_float"] + LOW),
    "upright": ("small", ["-d", "sift_upright"] + LOW),
    "grid": ("small", LOW + contrast("GridSort")),
    "scale-steps": ("small", LOW + contrast("GridSortScaleSteps")),
    "octaves": ("small", LOW + contrast("GridSortOctaves")),
    "octave-steps": ("small", LOW + contrast("GridSortOctaveSteps")),
    "unfiltered": ("small", LOW + contrast("NoFiltering")),
    "suppression": ("small", LOW + contrast("NonExtremaFiltering")),
    "adaptive": ("small", LOW + contrast("AdaptiveToMedianVariance")),
    "no-grid": ("small", LOW + ["--gridFiltering", "False"]),
    "count": ("small", ["--maxNbFeatures", "3000"]),
    "high": ("small", LOW + ["--describerQuality", "high"]),
    "coarse": ("small", LOW + ["--describerQuality", "low"]),
    "dsp": ("small", DSP + LOW),
    "dsp-grid": ("small", DSP + LOW + contrast("GridSort")),
    "dsp-scale-steps": ("small", DSP + LOW + contrast("GridSortScaleSteps")),
    "dsp-no-grid": ("small", DSP + LOW + ["--gridFiltering", "False"] + contrast("GridSort")),
    "dsp-adaptive": ("small", DSP + LOW + contrast("AdaptiveToMedianVariance")),
    "dsp-high": ("small", DSP + LOW + ["--describerQuality", "high"]),
    "dsp-coarse": ("small", DSP + LOW + ["--describerQuality", "low"]),
    "both": ("small", ["-d", "sift,dspsift"] + LOW),
    "range": ("small", LOW + ["--rangeStart", "1", "--rangeSize", "5"]),
    "mask": ("small", LOW + ["--masksFolder", "MASKS"]),
    "mask-invert": ("small", DSP + LOW + ["--masksFolder", "MASKS", "--maskInvert", "True"]),
    "fisheye": ("fisheye", LOW),
    "fisheye-dsp": ("fisheye", DSP + LOW),
}


def upstream(program, args):
    env = dict(os.environ, ALICEVISION_ROOT=str(INSTALL))
    command = [str(INSTALL / f"bin/aliceVision_{program}")] + args
    subprocess.run(command, env=env, check=True, capture_output=True)


def write_png(path, width, height, value_at):
    """An 8-bit gray PNG."""
    rows = b"".join(
        b"\0" + bytes(value_at(x, y) for x in range(width)) for y in range(height)
    )

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(rows))
        + chunk(b"IEND", b"")
    )


def mask_value(x, y):
    # Values around the darkest one that upstream still sees as set (7).
    if y < 300:
        return {0: 0, 1: 3, 2: 6, 3: 7}.get(x // 200, 255)
    return 0 if 500 < x < 900 and 400 < y < 900 else 255


def prepare():
    """The scenes and masks the cases read."""
    images = WORK / "images"
    small = WORK / "small.sfm"
    if not small.exists():
        shutil.rmtree(images, ignore_errors=True)
        images.mkdir(parents=True)
        for name, left, top in CROPS:
            subprocess.run(
                ["sips", "-c", str(CROP_HEIGHT), str(CROP_WIDTH), "--cropOffset",
                 str(top), str(left), str(PHOTOS / name), "-s", "format", "png",
                 "--out", str(images / Path(name).with_suffix(".png"))],
                check=True, capture_output=True)
        upstream("cameraInit", [
            "--imageFolder", str(images), "--output", str(small),
            "--sensorDatabase", str(INSTALL / "share/aliceVision/cameraSensors.db")])

    scene = json.loads(small.read_text())
    for intrinsic in scene["intrinsics"]:
        intrinsic.update(
            type="equidistant", distortionType="none", undistortionType="none",
            distortionParams="", undistortionParams="",
            fisheyeCircleCenterX="780", fisheyeCircleCenterY="630",
            fisheyeCircleRadius="520")
    (WORK / "fisheye.sfm").write_text(json.dumps(scene, indent=4))

    masks = WORK / "masks"
    if not masks.exists():
        masks.mkdir()
        # One named by the view's id, one like its image.
        views = sorted(scene["views"], key=lambda view: view["path"])
        for view, name in zip(views, [views[0]["viewId"], Path(views[1]["path"]).stem]):
            write_png(masks / f"{name}.png", CROP_WIDTH, CROP_HEIGHT, mask_value)
    return {"full": FULL, "small": small, "fisheye": WORK / "fisheye.sfm"}


def read_features(folder, name):
    """The (line, descriptor) pairs of one view and describer."""
    lines = (folder / f"{name}.feat").read_text().splitlines()
    data = (folder / f"{name}.desc").read_bytes()
    count = struct.unpack("<Q", data[:8])[0]
    size = (len(data) - 8) // count if count else 0
    assert count == len(lines) and len(data) == 8 + count * size, (folder, name)
    return [(line, data[8 + i * size:8 + (i + 1) * size]) for i, line in enumerate(lines)]


def on_last_row(y, height):
    """Whether a keypoint at `y` is on the last row of an octave it can come from."""
    return any(int(y / 2**o + 0.5) == int(height / 2**o) - 1 for o in range(-1, 8))


def run_case(name, scene, options):
    height = max(int(v["height"]) for v in json.loads(scene.read_text())["views"])
    options = [str(WORK / "masks") if o == "MASKS" else o for o in options]
    args = ["--input", str(scene)] + options
    theirs = WORK / "upstream" / name
    record = theirs / "arguments.json"
    if not record.exists() or json.loads(record.read_text()) != args:
        shutil.rmtree(theirs, ignore_errors=True)
        # Upstream only creates the last folder of the path.
        theirs.parent.mkdir(exist_ok=True)
        upstream("featureExtraction", args + ["--output", str(theirs)])
        record.write_text(json.dumps(args))
    ours = WORK / "port" / name
    shutil.rmtree(ours, ignore_errors=True)
    env = dict(os.environ, ALICEVISION_ROOT=str(INSTALL))
    command = [str(PORT), "featureExtraction"] + args + ["--output", str(ours)]
    subprocess.run(command, env=env, check=True, capture_output=True)

    names = sorted(p.stem for p in theirs.glob("*.feat"))
    mine = sorted(p.stem for p in ours.glob("*.feat"))
    if names != mine:
        return f"files differ: upstream {names}, port {mine}"
    total = only_theirs = only_ours = ties = descriptors = identical = edge = 0
    for stem in names:
        a, b = read_features(theirs, stem), read_features(ours, stem)
        total += len(a)
        identical += a == b
        missing = collections.Counter(a) - collections.Counter(b)
        extra = collections.Counter(b) - collections.Counter(a)
        only_theirs += sum(missing.values())
        only_ours += sum(extra.values())
        point = lambda line: tuple(line.split()[:3])
        lines = {line for line, _ in extra}
        points = {point(line) for line in lines}
        for (line, _), count in missing.items():
            if not stem.endswith("dspsift") and on_last_row(float(line.split()[1]), height):
                edge += count
            elif line in lines:
                descriptors += count
            elif point(line) in points:
                ties += count
    if not (only_theirs or only_ours):
        order = "files identical" if identical == len(names) else "same features"
        return f"{order} ({total} features)"
    return (f"{total} features: {only_theirs} only upstream, {only_ours} only port; of "
            f"these {ties} orientation ties, {edge} on the last row, "
            f"{descriptors} other descriptors")


def main():
    WORK.mkdir(parents=True, exist_ok=True)
    scenes = prepare()
    for name in sys.argv[1:] or CASES:
        scene, options = CASES[name]
        try:
            result = run_case(name, scenes[scene], options)
        except subprocess.CalledProcessError as error:
            result = f"{Path(error.cmd[0]).name} failed: {error.stderr.decode()[-500:]}"
        print(f"{name}: {result}", flush=True)


if __name__ == "__main__":
    main()
