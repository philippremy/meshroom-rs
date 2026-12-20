#!/usr/bin/env python3
"""Compares the port's depthMapEstimation with upstream's SYCL build on the CPU.

Its maps are compared with upstream's: the final ones and those of the steps in between
(--exportIntermediateDepthSimMaps: _sgm, _sgmUpscaled and _refinedFused), pixel by pixel, and the
headers attribute by attribute.

Usage: python3 -I baseline/compare_depth_maps.py [--upstream folder] [--downscale 8] [options]
Other options go to both programs, e.g. --tileBufferWidth 256; give --upstream a folder of its
own for them.
(by default the six views of baseline/reference_chain.sh, and `cargo build --release`; needs
baseline/build_sycl.sh omp). Upstream takes minutes: a folder that already holds its maps is
not computed again.
"""
import argparse
import struct
import subprocess
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "tmp/baseline"
UPSTREAM = BASE / "build/aliceVision_sycl/Darwin-arm64/aliceVision_depthMapEstimation"
PORT = ROOT / "tmp/target/release/alicevision"
WORK = ROOT / "tmp/compare_depth"
ENVIRONMENT = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"), "PATH": "/usr/bin:/bin",
               "ALICEVISION_ROOT": str(BASE / "install")}


def read(path):
    """The attributes of a one-channel, zips- or uncompressed scanline EXR, and its values."""
    data = path.read_bytes()
    at = 8
    attributes = {}

    def text():
        nonlocal at
        end = data.index(0, at)
        found, at = data[at:end].decode(), end + 1
        return found

    while data[at]:
        name, kind = text(), text()
        size = struct.unpack_from("<i", data, at)[0]
        value = data[at + 4:at + 4 + size]
        at += 4 + size
        if kind == "string":
            attributes[name] = value.decode()
        elif kind in ("int", "float", "box2i", "v2f"):
            layout = {"int": "<i", "float": "<f", "box2i": "<4i", "v2f": "<2f"}[kind]
            attributes[name] = struct.unpack(layout, value)
        elif kind in ("v3d", "m33d", "m44d"):
            attributes[name] = struct.unpack(f"<{size // 8}d", value)
        else:
            attributes[name] = value
    at += 1
    left, top, right, bottom = attributes["dataWindow"]
    width, height = right - left + 1, bottom - top + 1
    channels = attributes["channels"]
    letter, bytes_each = {1: ("e", 2), 2: ("f", 4)}[channels[channels.index(0) + 1]]
    values = [0.0] * (width * height)
    for offset in struct.unpack_from(f"<{height}q", data, at):
        row, size = struct.unpack_from("<ii", data, offset)
        block = data[offset + 8:offset + 8 + size]
        if size < width * bytes_each:
            # Zip with a predictor, the bytes of each value split between the two halves.
            raw = bytearray(zlib.decompress(block))
            for i in range(1, len(raw)):
                raw[i] = (raw[i - 1] + raw[i] - 128) & 255
            half = (len(raw) + 1) // 2
            block = bytearray(len(raw))
            block[0::2], block[1::2] = raw[:half], raw[half:]
        values[(row - top) * width:(row - top + 1) * width] = struct.unpack(
            f"<{width}{letter}", bytes(block))
    return attributes, values


def share(count, of):
    return f"{100 * count / of:.3f} %" if of else "-"


def compare_values(name, ours, theirs):
    if name.startswith("depth"):
        both = [(a, b) for a, b in zip(ours, theirs) if a > 0 and b > 0]
        one = sum((a > 0) != (b > 0) for a, b in zip(ours, theirs))
        apart = [abs(a - b) / b for a, b in both]
    else:
        both, one = list(zip(ours, theirs)), 0
        apart = [abs(a - b) for a, b in both]
    return (f"equal {share(sum(a == b for a, b in both), len(both))}, over 0.1 % "
            f"{share(sum(d > 1e-3 for d in apart), len(apart))}, over 1 % "
            f"{share(sum(d > 1e-2 for d in apart), len(apart))}, only one {one}")


def compare_headers(ours, theirs):
    """What differs, numbers aside that differ in the last digits."""
    found = [f"{name} only upstream" for name in theirs.keys() - ours.keys()]
    found += [f"{name} only in the port" for name in ours.keys() - theirs.keys()]
    for name in ours.keys() & theirs.keys():
        a, b = ours[name], theirs[name]
        if isinstance(a, tuple) and isinstance(b, tuple) and len(a) == len(b):
            largest = max(abs(x - y) / max(abs(y), 1) for x, y in zip(a, b))
            limit = 1e-2 if name.startswith("AliceVision:m") or "nbDepth" in name else 1e-9
            if largest > limit:
                found.append(f"{name} {largest:.1e} apart")
        elif a != b:
            found.append(f"{name}: {a!r} against {b!r}")
    return sorted(found)


def main():
    chain = ROOT / "tmp/compare_chain/mini6/upstream"
    parser = argparse.ArgumentParser()
    parser.add_argument("--scene", default=chain / "SfMColorizing/sfmData.usda", type=Path)
    parser.add_argument("--images", default=WORK / "mini6/dense", type=Path,
                        help="the images of prepareDenseScene")
    parser.add_argument("--upstream", default=WORK / "maps/upstream", type=Path)
    parser.add_argument("--downscale", default="8")
    parser.add_argument("--max-views", default="5")
    args, options = parser.parse_known_args()
    arguments = ["--input", args.scene, "--imagesFolder", args.images, "--downscale",
                 args.downscale, "--maxTCams", args.max_views,
                 "--exportIntermediateDepthSimMaps", "true", *options]

    def run(command, out, env=None):
        out.mkdir(parents=True, exist_ok=True)
        with open(out.with_suffix(".log"), "w") as log:
            subprocess.run(["/usr/bin/time", "-l", *map(str, command), *map(str, arguments),
                            "--output", str(out)], stdout=log, stderr=log, env=env, check=True)

    if not any(args.upstream.glob("*_depthMap_sgm.exr")):
        run([UPSTREAM], args.upstream, ENVIRONMENT)
    ours = WORK / "maps/port"
    for old in ours.glob("*.exr"):
        old.unlink()
    run([PORT, "depthMapEstimation"], ours)

    headers = set()
    for theirs in sorted(args.upstream.glob("*.exr")):
        if not (ours / theirs.name).exists():
            print(f"{theirs.name}: not written by the port")
            continue
        our_header, our_values = read(ours / theirs.name)
        their_header, their_values = read(theirs)
        view, _, rest = theirs.name.removesuffix(".exr").partition("_")
        print(f"{view} {rest:26}: {compare_values(rest, our_values, their_values)}")
        headers.update(f"{rest}: {line}" for line in compare_headers(our_header, their_header))
    print("headers:", "the same" if not headers else "")
    for line in sorted(headers):
        print("  " + line)


if __name__ == "__main__":
    main()
