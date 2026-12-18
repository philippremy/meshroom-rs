#!/usr/bin/env python3
"""Compares the port's relativePoseEstimating with the baseline's, on the same tracks.

The estimation is random and rounding changes which samples win, so the two need not agree
exactly. The port run on the tracks with their positions changed in the 13th digit shows
how far rounding alone moves the results. The port's output must not depend on the threads
or on the split into chunks. Upstream's output is kept between runs.

Usage: python3 -I baseline/compare_relative_poses.py [--set mini3|mini6] [case...]
(after baseline/reference.sh, baseline/compare_tracks.py and `cargo build --release`)
"""
import argparse
import json
import math
import random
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
WORK = ROOT / "tmp/compare_relative_poses"
ENVIRONMENT = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"),
               "ALICEVISION_ROOT": str(INSTALL), "OMP_NUM_THREADS": "1"}

# name -> (the compare_tracks.py case whose tracks are used, options, with the pair list)
CASES = {
    # As Meshroom runs it: forks kept by tracksBuilding, 100 inliers and the pair list.
    "meshroom": ("forks-kept", ["--minInliers", "100"], True),
    "all-pairs": ("default", ["--minInliers", "100"], False),
    "defaults": ("forks-kept", [], False),
    "chosen-threshold": ("forks-kept", ["--distanceThreshold", "0"], False),
    "putative": ("putative", [], False),
    "rotation": ("forks-kept", ["--enforcePureRotation", "True", "--minInliers", "10",
                                "--distanceThreshold", "40"], False),
}


def run(command, log, env=None):
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.monotonic()
    with open(log, "w") as out:
        code = subprocess.run(command, stdout=out, stderr=out, env=env).returncode
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime
    if code != 0:
        print(f"  failed with {code}: see {log}")
    return code == 0, f"{time.monotonic() - start:6.2f} s wall, {cpu:6.1f} s CPU"


def read(path):
    """{(reference, next): record}. Upstream writes several lists past a thousand pairs."""
    text, at, records = path.read_text(), 0, []
    while at < len(text):
        values, at = json.JSONDecoder().raw_decode(text, at)
        records += values
        while at < len(text) and text[at].isspace():
            at += 1
    return {(r["reference"], r["next"]): r for r in records}


def matrix(vector):
    """The rotation of a rotation vector."""
    angle = math.sqrt(sum(v * v for v in vector))
    if angle == 0:
        return [[float(i == j) for j in range(3)] for i in range(3)]
    x, y, z = (v / angle for v in vector)
    cross = [[0, -z, y], [z, 0, -x], [-y, x, 0]]
    square = [[sum(cross[i][k] * cross[k][j] for k in range(3)) for j in range(3)]
              for i in range(3)]
    return [[(i == j) + math.sin(angle) * cross[i][j] + (1 - math.cos(angle)) * square[i][j]
             for j in range(3)] for i in range(3)]


def rotation_between(a, b):
    a, b = matrix(a), matrix(b)
    norm = math.sqrt(sum((a[i][j] - b[i][j]) ** 2 for i in range(3) for j in range(3)))
    return math.degrees(2 * math.asin(min(1.0, norm / math.sqrt(8))))


def direction_between(a, b):
    cross = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    dot = sum(p * q for p, q in zip(a, b))
    return math.degrees(math.atan2(math.sqrt(sum(c * c for c in cross)), dot))


def compare(name, first, second):
    both = sorted(first.keys() & second.keys())
    one_sided = len(first.keys() ^ second.keys())
    measures = {
        "rotation (deg)": [rotation_between(first[p]["R"], second[p]["R"]) for p in both],
        "direction (deg)": [direction_between(first[p]["t"], second[p]["t"]) for p in both],
        "errorMax (rel)": [abs(first[p]["errorMax"] / second[p]["errorMax"] - 1) for p in both],
        "score": [abs(first[p]["score"] - second[p]["score"]) for p in both],
    }
    print(f"  {name}: {len(first)} / {len(second)} pairs, {one_sided} on one side only")
    for measure, values in measures.items():
        if values:
            values.sort()
            print(f"    {measure:16} median {values[len(values) // 2]:.2e}  "
                  f"90% {values[len(values) * 9 // 10]:.2e}  largest {values[-1]:.2e}")


def perturbed(tracks, path):
    generator = random.Random(1)
    data = json.loads(tracks.read_text())
    for _, track in data:
        for _, item in track["featPerView"]:
            item["coords"] = [c * (1 + generator.uniform(-1e-13, 1e-13))
                              for c in item["coords"]]
    path.write_text(json.dumps(data))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--set", default="mini6")
    parser.add_argument("cases", nargs="*")
    arguments = parser.parse_args()
    reference = BASE / "reference" / arguments.set
    scene = reference / "cameraInit.sfm"
    failed = False
    for name in arguments.cases or CASES:
        source, options, listed = CASES[name]
        tracks = ROOT / "tmp/compare_tracks" / arguments.set / source / "upstream.json"
        work = WORK / arguments.set / name
        work.mkdir(parents=True, exist_ok=True)
        options = [*options, *(["--imagePairsList", reference / "imagePairs.txt"]
                               if listed else [])]

        def estimate(program, label, extra=(), tracks=tracks, env=None):
            folder = work / label
            shutil.rmtree(folder, ignore_errors=True)
            folder.mkdir()
            ok, took = run([*program, "--input", scene, "--tracksFilename", tracks,
                            "--output", folder, *options, *extra], work / f"{label}.log", env)
            return ok, took, folder

        print(name)
        upstream = work / "upstream"
        if not (work / "done").exists():
            ok, took, _ = estimate([INSTALL / "bin/aliceVision_relativePoseEstimating"],
                                   "upstream", env=ENVIRONMENT)
            if not ok:
                failed = True
                continue
            (work / "done").write_text(took)
        program = [PORT, "relativePoseEstimating"]
        ok, took, port = estimate(program, "port")
        if not ok:
            failed = True
            continue
        print(f"  upstream {(work / 'done').read_text()}\n  port     {took}")
        ours = read(port / "pairs_0.json")
        compare("upstream / port", read(upstream / "pairs_0.json"), ours)

        moved = work / "perturbed.json"
        perturbed(tracks, moved)
        ok, _, folder = estimate(program, "rounding", tracks=moved)
        if ok:
            compare("port / port with moved positions", ours, read(folder / "pairs_0.json"))

        _, _, folder = estimate(program, "one-thread", ["--maxCoresAvailable", "1"])
        same = read(folder / "pairs_0.json") == ours
        chunks = {}
        for part in range(5):
            _, _, folder = estimate(program, "chunk", ["--rangeIteration", str(part),
                                                       "--rangeBlocksCount", "5"])
            chunks.update(read(folder / f"pairs_{part}.json"))
        print(f"  one thread {'identical' if same else 'DIFFERENT'}, "
              f"five chunks {'identical' if chunks == ours else 'DIFFERENT'}")
        failed |= not same or chunks != ours
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
