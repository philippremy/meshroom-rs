#!/usr/bin/env python3
"""Compares every stage of the port of VLFeat with upstream's library, bit for bit.

By default on small crops of one Monstree photo; --full adds the whole photo.
"""

import argparse
import struct
import subprocess
from array import array
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INSTALL = ROOT / "tmp/baseline/install"
SOURCE = ROOT / "tmp/upstream/AliceVision/src/nonFree/sift"
PHOTO = ROOT / "tmp/datasets/monstree/mini3/IMG_1024.JPG"
WORK = ROOT / "tmp/compare_sift"
EXAMPLES = ROOT / "tmp/target/release/examples"

# name, crop (left, top, width, height), first octave, levels, peak threshold, edge threshold
CASES = [
    ("middle", (1200, 800, 400, 300), -1, 3, 0.005, 10.0),
    ("unfiltered", (1200, 800, 400, 300), -1, 3, 0.0, 10.0),
    ("odd", (901, 501, 317, 243), 0, 3, 0.001, 10.0),
    ("six_levels", (900, 700, 320, 240), -1, 6, 0.001, 10.0),
    ("second_octave", (600, 400, 640, 480), 1, 3, 0.001, 10.0),
    ("tiny", (1300, 900, 40, 33), -1, 3, 0.0, 10.0),
]

# name, bytes per item
SECTIONS = {
    "detected": 9 * 4,
    "inside": 9 * 4,
    "oriented": 10 * 4,
    "patches": 31 * 31 * 4,
    "gradients": 31 * 31 * 8,
    "dsp_descriptors": 128 * 4,
    "keypoints": 9 * 4,
    "angles": 8,
    "descriptors": 128 * 4,
}


def build():
    WORK.mkdir(parents=True, exist_ok=True)
    frameworks = INSTALL / "lib"
    subprocess.run(
        ["xcrun", "clang", "-O2", "-DVL_DISABLE_SSE2", "-DVL_DISABLE_AVX", f"-I{SOURCE}",
         str(ROOT / "baseline/sift/dump.c"), "-o", str(WORK / "dump"),
         f"-F{frameworks}", "-framework", "aliceVision_vlsift", f"-Wl,-rpath,{frameworks}"],
        check=True,
    )
    subprocess.run(
        ["cargo", "build", "--release", "--quiet", "-p", "av-features", "--example", "sift_dump",
         "-p", "av-image", "--example", "gray"],
        cwd=ROOT, check=True,
    )


def gray(photo):
    """The photo's gray values, as the port reads them."""
    path = WORK / "photo.f32"
    size = subprocess.run(
        [EXAMPLES / "gray", photo, path], check=True, capture_output=True, text=True,
    ).stdout.split()
    values = array("f")
    values.frombytes(path.read_bytes())
    return values, int(size[0]), int(size[1])


def sections(path):
    data = path.read_bytes()
    result, at = {}, 0
    while at < len(data):
        name = data[at:at + 16].rstrip(b"\0").decode()
        (size,) = struct.unpack_from("<Q", data, at + 16)
        result[name] = data[at + 24:at + 24 + size]
        at += 24 + size
    return result


def describe_difference(name, upstream, port):
    item = SECTIONS[name]
    common = min(len(upstream), len(port))
    at = next((i for i in range(0, common, 4) if upstream[i:i + 4] != port[i:i + 4]), None)
    text = f"{name}: upstream {len(upstream) // item}, port {len(port) // item}"
    if at is not None:
        kind = "<d" if name == "angles" else "<f"
        start = at - at % struct.calcsize(kind)
        pair = [struct.unpack_from(kind, side, start)[0] for side in (upstream, port)]
        differing = sum(upstream[i:i + 4] != port[i:i + 4] for i in range(0, common, 4))
        text += (f", first difference in item {at // item} at value {(at % item) // 4}: "
                 f"{pair[0]!r} != {pair[1]!r}; {differing} of {common // 4} words differ")
    return text


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true", help="also compare the whole photo")
    parser.add_argument("case", nargs="*", help="only these cases")
    arguments = parser.parse_args()
    build()
    values, width, height = gray(PHOTO)
    cases = list(CASES)
    if arguments.full:
        cases.append(("photo", (0, 0, width, height), -1, 3, 0.005, 10.0))
    failed = 0
    for name, (left, top, w, h), *settings in cases:
        if arguments.case and name not in arguments.case:
            continue
        crop = array("f")
        for y in range(top, top + h):
            crop.extend(values[y * width + left:y * width + left + w])
        image = WORK / f"{name}.f32"
        image.write_bytes(crop.tobytes())
        outputs = []
        for program, side in ((WORK / "dump", "upstream"), (EXAMPLES / "sift_dump", "port")):
            output = WORK / f"{name}.{side}"
            subprocess.run(
                [program, str(w), str(h), image, output, *map(str, settings)], check=True,
            )
            outputs.append(sections(output))
        upstream, port = outputs
        different = [s for s in SECTIONS if upstream[s] != port.get(s)]
        counts = ", ".join(
            f"{len(upstream[s]) // SECTIONS[s]} {s}" for s in ("oriented", "keypoints"))
        print(f"{name}: {'DIFFERS' if different else 'identical'} ({counts})")
        for section in different:
            print("   ", describe_difference(section, upstream[section], port.get(section, b"")))
        failed += bool(different)
    raise SystemExit(1 if failed else 0)


if __name__ == "__main__":
    main()
