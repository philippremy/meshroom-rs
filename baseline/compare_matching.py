#!/usr/bin/env python3
"""Compares the port's featureMatching with the baseline's.

Neither the search for neighbours nor the robust estimation is expected to give the same
matches, so each case prints how much the two agree. The port keeps every match that upstream
keeps after its duplicate filter, and more (see docs/upstream-quirks.md), and its exact
search must find all of upstream's brute force matches.

Each case runs once with each program, and then the port's geometric filtering on upstream's
putative matches, so that both filter the same input. Upstream's output is kept between runs.

Usage: python3 -I baseline/compare_matching.py [--set mini3|mini6] [case...]
(after baseline/reference.sh and `cargo build --release --bins --examples`)
"""
import argparse
import os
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
FILTER = ROOT / "tmp/target/release/examples/filter_matches"
WORK = ROOT / "tmp/compare_matching"

# name -> options
CASES = {
    "brute-force": ["-p", "BRUTE_FORCE_L2", "-g", "no_filtering"],
    "default": [],
    "cascade": ["-p", "CASCADE_HASHING_L2"],
    "fast-cascade": ["-p", "FAST_CASCADE_HASHING_L2"],
    "exact": ["-p", "BRUTE_FORCE_L2"],
    "cross": ["--crossMatching", "True"],
    "loransac": ["--geometricEstimator", "loransac"],
    "distorted": ["-g", "fundamental_with_distortion"],
    "essential": ["-g", "essential_matrix"],
    "homography": ["-g", "homography_matrix"],
    "growing": ["-g", "homography_growing"],
    "guided": ["--guidedMatching", "True"],
    "guided-homography": ["-g", "homography_matrix", "--guidedMatching", "True"],
    "known-poses": ["--matchFromKnownCameraPoses", "True"],
}
# Cases whose geometric filtering can be run on upstream's putative matches.
SAME_INPUT = {"default", "distorted", "essential", "homography", "growing", "guided",
              "guided-homography"}


def read(folder):
    """{(view, view): {type: set of (feature, feature)}} of a folder's match files."""
    pairs = {}
    for path in sorted(folder.glob("*matches.txt")):
        words = iter(path.read_text().split())
        for first in words:
            pair = (int(first), int(next(words)))
            types = {}
            for _ in range(int(next(words))):
                kind, count = next(words), int(next(words))
                types[kind] = {(int(next(words)), int(next(words))) for _ in range(count)}
            pairs[pair] = types
    return pairs


def flat(matches):
    return {(pair, kind, m) for pair, types in matches.items()
            for kind, found in types.items() for m in found}


def agreement(name, upstream, port):
    a, b = flat(upstream), flat(port)
    both = len(a & b)
    worst = 1.0
    for pair in upstream.keys() & port.keys():
        x = {(k, m) for k, s in upstream[pair].items() for m in s}
        y = {(k, m) for k, s in port[pair].items() for m in s}
        if x | y:
            worst = min(worst, len(x & y) / len(x | y))
    only = len(upstream.keys() - port.keys()), len(port.keys() - upstream.keys())
    print(f"  {name:<12} pairs {len(upstream):>3} / {len(port):>3} (only one side: {only[0]}, {only[1]})"
          f"  matches {len(a):>6} / {len(b):>6}  shared {both:>6}"
          f"  overlap {both / max(1, len(a | b)):.3f}  worst pair {worst:.3f}")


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


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--set", default="mini6")
    parser.add_argument("cases", nargs="*")
    arguments = parser.parse_args()
    reference = BASE / "reference" / arguments.set
    for name in arguments.cases or CASES:
        options = CASES[name]
        scene = reference / ("sfm.sfm" if name == "known-poses" else "cameraInit.sfm")
        common = ["--input", scene, "--featuresFolders", reference / "features",
                  "--imagePairsList", reference / "imagePairs.txt",
                  "--savePutativeMatches", "True", *options]
        work = WORK / arguments.set / name
        upstream, port, same = work / "upstream", work / "port", work / "same-input"
        print(name)
        if not (upstream / "done").exists():
            shutil.rmtree(upstream, ignore_errors=True)
            (upstream / "putativeMatches").mkdir(parents=True)
            environment = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"),
                           "ALICEVISION_ROOT": str(INSTALL)}
            ok, took = run([INSTALL / "bin/aliceVision_featureMatching", *common,
                            "--output", upstream], upstream / "log.txt", environment)
            if not ok:
                continue
            (upstream / "done").write_text(took)
        shutil.rmtree(port, ignore_errors=True)
        port.mkdir(parents=True)
        ok, took = run([PORT, "featureMatching", *common, "--output", port], port / "log.txt")
        if not ok:
            continue
        print(f"  upstream {(upstream / 'done').read_text()}\n  port     {took}")
        agreement("putative", read(upstream / "putativeMatches"), read(port / "putativeMatches"))
        agreement("geometric", read(upstream), read(port))
        if name in SAME_INPUT:
            shutil.rmtree(same, ignore_errors=True)
            same.mkdir(parents=True)
            kind = options[options.index("-g") + 1] if "-g" in options else "fundamental_matrix"
            environment = dict(os.environ)
            if "--guidedMatching" in options:
                environment["GUIDED"] = "1"
            ok, _ = run([FILTER, scene, reference / "features",
                         upstream / "putativeMatches/0.matches.txt", kind, same],
                        same / "log.txt", environment)
            if ok:
                agreement("same input", read(upstream), read(same))


if __name__ == "__main__":
    sys.exit(main())
