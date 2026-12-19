#!/usr/bin/env python3
"""Compares the port's sfmBootstrapping with the baseline's, on the same tracks and pairs.

Nothing in the classic method is random, so both must choose the same pair and give the same
scene: the same landmarks with the same observations, and numbers equal but for rounding.
USD outputs are read through upstream's convertSfMFormat, which shows that upstream can
read the port's.

Usage: python3 -I baseline/compare_bootstrap.py [--set mini3|mini6] [case...]
(after baseline/reference.sh, baseline/reference_chain.sh and `cargo build --release`)
"""
import argparse
import json
import resource
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "tmp/baseline"
INSTALL = BASE / "install"
PORT = ROOT / "tmp/target/release/alicevision"
WORK = ROOT / "tmp/compare_bootstrap"
ENVIRONMENT = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"),
               "ALICEVISION_ROOT": str(INSTALL)}
TOLERANCE = 1e-9

# name -> (input, output format, options). {a} and {b} are the file names of the first and
# last image, {near} the view id of the second.
CASES = {
    "meshroom": ("cameraInit", "usda", []),
    "json": ("cameraInit", "sfm", []),
    "both-images": ("cameraInit", "sfm", ["--initialPairA", "{a}", "--initialPairB", "{near}"]),
    "unusable-images": ("cameraInit", "sfm", ["--initialPairA", "{a}", "--initialPairB", "{b}"]),
    "first-image": ("cameraInit", "sfm", ["--initialPairA", "{a}"]),
    "second-image": ("cameraInit", "sfm", ["--initialPairB", "{b}"]),
    "narrow": ("cameraInit", "sfm", ["--maxAngleInitialPair", "25"]),
    "wide": ("cameraInit", "sfm", ["--minAngleHardInitialPair", "12"]),
    "below-soft": ("cameraInit", "sfm", ["--minAngleSoftInitialPair", "39"]),
    "no-pair": ("cameraInit", "sfm", ["--maxAngleInitialPair", "0.5"]),
    "one-posed": ("one-posed", "sfm", []),
    "started": ("sfm", "sfm", []),
}


def run(command, log, env=None):
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.monotonic()
    with open(log, "w") as out:
        code = subprocess.run(command, stdout=out, stderr=out, env=env).returncode
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime
    return code, f"{time.monotonic() - start:6.2f} s wall, {cpu:5.1f} s CPU"


def scene(path):
    """A .sfm file, its lists keyed by identifier."""
    data = json.loads(path.read_text())
    for name, key in (("views", "viewId"), ("intrinsics", "intrinsicId"), ("poses", "poseId"),
                      ("structure", "landmarkId")):
        if name in data:
            data[name] = {item[key]: item for item in data[name]}
    for landmark in data.get("structure", {}).values():
        landmark["observations"] = {o["observationId"]: o for o in landmark["observations"]}
    return data


def difference(a, b, where, found):
    """Collects where two trees differ by more than rounding, and returns the largest
    difference of two numbers, relative or absolute, whichever is smaller."""
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(a.keys() ^ b.keys()):
            found.append(f"{where}/{key} on one side only")
        return max((difference(a[k], b[k], f"{where}/{k}", found)
                    for k in a.keys() & b.keys()), default=0.0)
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((difference(x, y, f"{where}/{i}", found)
                    for i, (x, y) in enumerate(zip(a, b))), default=0.0)
    if a == b:
        return 0.0
    try:
        x, y = float(a), float(b)
    except (TypeError, ValueError):
        found.append(f"{where}: {str(a)[:60]!r} / {str(b)[:60]!r}")
        return 0.0
    apart = abs(x - y) / max(1.0, abs(x), abs(y))
    if not apart <= TOLERANCE:
        found.append(f"{where}: {a} / {b}")
    return apart


def as_json(path, folder, name):
    """The scene of a file, read by upstream if it is not JSON."""
    if path.suffix == ".sfm":
        return scene(path)
    converted = folder / f"{name}.sfm"
    code, _ = run([INSTALL / "bin/aliceVision_convertSfMFormat", "--input", path,
                   "--output", converted, "--describerTypes", "dspsift,sift"],
                  folder / f"{name}.log", ENVIRONMENT)
    if code != 0:
        sys.exit(f"upstream cannot read {path}")
    return scene(converted)


def one_posed(work, reference):
    """The scene upstream's bootstrap starts, with one of its two poses taken out."""
    data = json.loads((reference / "chain/cameras.sfm").read_text())
    del data["poses"][1]
    path = work / "one_posed.sfm"
    path.write_text(json.dumps(data))
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--set", default="mini6")
    parser.add_argument("cases", nargs="*")
    arguments = parser.parse_args()
    reference = BASE / "reference" / arguments.set
    views = sorted(json.loads((reference / "cameraInit.sfm").read_text())["views"],
                   key=lambda v: v["path"])
    names = {"a": Path(views[0]["path"]).name, "b": Path(views[-1]["path"]).name,
             "near": views[1]["viewId"]}
    failed = False
    for name in arguments.cases or CASES:
        source, suffix, options = CASES[name]
        work = WORK / arguments.set / name
        shutil.rmtree(work, ignore_errors=True)
        work.mkdir(parents=True)
        inputs = {"cameraInit": reference / "cameraInit.sfm", "sfm": reference / "sfm.sfm"}
        input_file = inputs.get(source) or one_posed(work, reference)
        results = {}
        for who, program, env in (
                ("upstream", [INSTALL / "bin/aliceVision_sfmBootstrapping"], ENVIRONMENT),
                ("port", [PORT, "sfmBootstrapping"], None)):
            folder = work / who
            folder.mkdir()
            output, cameras = folder / f"bootstrap.{suffix}", folder / "cameras.sfm"
            code, took = run([*program, "--input", input_file, "--method", "classic",
                              "--tracksFilename", reference / "chain/tracks.json",
                              "--pairs", reference / "chain/relativePoses", "--output", output,
                              "--outputViewsAndPoses", cameras,
                              *(o.format(**names) for o in options)],
                             work / f"{who}.log", env)
            results[who] = (code, took, output, cameras)
        (first, up_took, up_out, up_cameras), (second, took, out, cameras) = (
            results["upstream"], results["port"])
        print(f"{name}\n  upstream exit {first}, {up_took}\n  port     exit {second}, {took}")
        if first != 0 or second != 0:
            if (first == 0) != (second == 0):
                print("  DIFFERENT: only one of them failed")
                failed = True
            continue
        for what, a, b in (("scene", up_out, out), ("cameras", up_cameras, cameras)):
            one = as_json(a, work, f"upstream-{what}")
            two = as_json(b, work, f"port-{what}")
            found = []
            largest = difference(one, two, "", found)
            print(f"  {what}: {len(one.get('poses', {}))} poses, "
                  f"{len(one.get('structure', {}))} / {len(two.get('structure', {}))} landmarks, "
                  f"largest difference {largest:.1e}, "
                  f"{'same' if not found else f'{len(found)} DIFFERENCES'}")
            for line in found[:6]:
                print(f"    {line}")
            failed |= bool(found)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
