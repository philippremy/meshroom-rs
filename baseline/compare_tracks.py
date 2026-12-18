#!/usr/bin/env python3
"""Compares the port's tracksBuilding with the baseline's, on the same matches.

Every track must have the same number, type and features, with the same positions and
scales. Then upstream's next program, relativePoseEstimating, must give the same output
from the port's tracks file as from upstream's. Upstream's tracks are kept between runs.

Usage: python3 -I baseline/compare_tracks.py [--set mini3|mini6] [case...]
(after baseline/reference.sh, baseline/compare_matching.py default, whose putative matches
give a harder input with many forks, and `cargo build --release`)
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
WORK = ROOT / "tmp/compare_tracks"
ENVIRONMENT = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"),
               "ALICEVISION_ROOT": str(INSTALL), "OMP_NUM_THREADS": "1"}

# name -> (matches, options)
CASES = {
    "default": (["verified"], []),
    "forks-kept": (["verified"], ["--filterTrackForks", "False"]),
    "long-tracks": (["verified"], ["--minInputTrackLength", "3"]),
    "limits": (["verified"], ["--minNumberOfMatches", "100", "--maxNumberOfMatches", "500"]),
    "putative": (["putative"], []),
    "putative-forks-kept": (["putative"], ["--filterTrackForks", "False"]),
    "two-folders": (["per-view", "putative"], ["--filterTrackForks", "False"]),
}


def split_per_view(source, folder):
    """Writes the matches of `source` as --matchFilePerImage does."""
    words = iter(source.read_text().split())
    files = {}
    for first in words:
        lines = files.setdefault(first, [])
        lines.append(f"{first} {next(words)}")
        types = int(next(words))
        lines.append(str(types))
        for _ in range(types):
            kind, count = next(words), int(next(words))
            lines.append(f"{kind} {count}")
            lines.extend(f"{next(words)} {next(words)}" for _ in range(count))
    folder.mkdir(parents=True, exist_ok=True)
    for view, lines in files.items():
        (folder / f"{view}.0.matches.txt").write_text("\n".join(lines) + "\n")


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
    """{number: (type, {view: (feature, x, y, scale, depth)})}"""
    return {number: (track["descType"],
                     {view: (item["featureId"], *item["coords"], item["scale"], item["depth"])
                      for view, item in track["featPerView"]})
            for number, track in json.loads(path.read_text())}


def relative_poses(scene, tracks, folder):
    """What upstream's relativePoseEstimating makes of a tracks file."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    ok, _ = run([INSTALL / "bin/aliceVision_relativePoseEstimating", "--input", scene,
                 "--tracksFilename", tracks, "--output", folder, "--minInliers", "100"],
                folder / "log.txt", ENVIRONMENT)
    return (folder / "pairs_0.json").read_text() if ok else None


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--set", default="mini6")
    parser.add_argument("cases", nargs="*")
    arguments = parser.parse_args()
    reference = BASE / "reference" / arguments.set
    scene = reference / "cameraInit.sfm"
    matching = ROOT / "tmp/compare_matching" / arguments.set / "default/upstream"
    folders = {
        "verified": reference / "matches",
        "putative": matching / "putativeMatches",
        "per-view": WORK / arguments.set / "per-view",
    }
    split_per_view(reference / "matches/0.matches.txt", folders["per-view"])
    failed = False
    for name in arguments.cases or CASES:
        matches, options = CASES[name]
        common = ["--input", scene, "--featuresFolders", reference / "features",
                  "--matchesFolders", *(folders[m] for m in matches), *options]
        work = WORK / arguments.set / name
        work.mkdir(parents=True, exist_ok=True)
        upstream, port = work / "upstream.json", work / "port.json"
        print(name)
        if not (work / "done").exists():
            ok, took = run([INSTALL / "bin/aliceVision_tracksBuilding", *common,
                            "--output", upstream], work / "upstream.log", ENVIRONMENT)
            if not ok:
                failed = True
                continue
            (work / "done").write_text(took)
        port.unlink(missing_ok=True)
        ok, took = run([PORT, "tracksBuilding", *common, "--output", port], work / "port.log")
        if not ok:
            failed = True
            continue
        print(f"  upstream {(work / 'done').read_text()}\n  port     {took}")
        a, b = read(upstream), read(port)
        differing = sum(a.get(n) != b.get(n) for n in a.keys() | b.keys())
        print(f"  tracks {len(a)} / {len(b)}, differing {differing}")
        first = relative_poses(scene, upstream, work / "poses-upstream")
        second = relative_poses(scene, port, work / "poses-port")
        same = first is not None and first == second
        pairs = len(json.loads(first)) if first else 0
        print(f"  relativePoseEstimating: {pairs} pairs, "
              f"{'identical' if same else 'DIFFERENT'} from the port's tracks")
        failed |= differing > 0 or not same
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
