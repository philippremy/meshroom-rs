#!/usr/bin/env python3
"""Compares the port's sfmExpanding with the baseline's, on the same start and tracks.

Both estimate poses and points from random samples, so their results are not the same number
for number, nor is upstream's the same from one run to the next when its samples differ. Each
program is run with several seeds, and the port is judged by whether its runs lie among
upstream's: poses, landmarks, observations, errors, the camera and, after a similarity
transform onto upstream's first run, the camera positions and orientations.

The 6 views start from baseline/reference_chain.sh's bootstrap. For the 41 views of the full
set, the start is made here with the baseline's programs, once.

Usage: python3 -I baseline/compare_expanding.py [--set mini6|full] [--seeds N]
(after baseline/reference.sh, baseline/reference_chain.sh and `cargo build --release`)
"""
import argparse
import json
import math
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "tmp/baseline"
INSTALL = BASE / "install"
PORT = ROOT / "tmp/target/release/alicevision"
WORK = ROOT / "tmp/compare_expanding"
ENVIRONMENT = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"),
               "ALICEVISION_ROOT": str(INSTALL)}


def upstream(program, *arguments):
    return [str(INSTALL / "bin" / f"aliceVision_{program}"), *map(str, arguments)]


def run(command, log, env=None):
    """Runs a program and returns its seconds and peak memory in MB."""
    with open(log, "w") as out:
        code = subprocess.run(["/usr/bin/time", "-l", *command], stdout=out, stderr=out,
                              env=env).returncode
    text = Path(log).read_text(errors="replace")
    if code != 0:
        raise SystemExit(f"{command[0]} failed, see {log}\n{text[-2000:]}")
    seconds = float(re.search(r"([0-9.]+) real", text).group(1))
    memory = int(re.search(r"(\d+)\s+maximum resident set size", text).group(1))
    return seconds, memory / 1e6


def start(name):
    """The bootstrapped scene and the tracks both programs are given."""
    if name != "full":
        chain = BASE / "reference" / name / "chain"
        return chain / "bootstrap.usda", chain / "tracks.json"
    out = WORK / name / "start"
    scene, tracks = out / "bootstrap.usda", out / "tracks.json"
    if scene.exists():
        return scene, tracks
    for folder in ("features", "matches", "relativePoses", "logs"):
        (out / folder).mkdir(parents=True, exist_ok=True)
    cameras, pairs = out / "cameraInit.sfm", out / "imagePairs.txt"
    steps = [
        ("cameraInit", "--imageFolder", ROOT / "tmp/datasets/monstree/full", "--sensorDatabase",
         INSTALL / "share/aliceVision/cameraSensors.db", "--output", cameras),
        ("featureExtraction", "--input", cameras, "--output", out / "features"),
        ("imageMatching", "--input", cameras, "--featuresFolders", out / "features",
         "--output", pairs),
        ("featureMatching", "--input", cameras, "--featuresFolders", out / "features",
         "--imagePairsList", pairs, "--output", out / "matches"),
        ("tracksBuilding", "--input", cameras, "--featuresFolders", out / "features",
         "--matchesFolders", out / "matches", "--filterTrackForks", "False", "--output", tracks),
        ("relativePoseEstimating", "--input", cameras, "--tracksFilename", tracks,
         "--imagePairsList", pairs, "--minInliers", "100", "--output", out / "relativePoses"),
        ("sfmBootstrapping", "--input", cameras, "--tracksFilename", tracks, "--method",
         "classic", "--pairs", out / "relativePoses", "--output", scene,
         "--outputViewsAndPoses", out / "cameras.sfm"),
    ]
    for program, *arguments in steps:
        print("--", program, flush=True)
        run(upstream(program, *arguments), out / "logs" / f"{program}.log", ENVIRONMENT)
    return scene, tracks


def rotation(values):
    """The rows of a rotation stored column after column."""
    return [[float(values[column * 3 + row]) for column in range(3)] for row in range(3)]


def measures(path):
    data = json.loads(path.read_text())
    views = {v["viewId"]: v for v in data["views"]}
    cameras = {}
    for i in data["intrinsics"]:
        width, height = float(i["width"]), float(i["height"])
        focal = float(i["focalLength"]) / float(i["sensorWidth"]) * width
        cameras[i["intrinsicId"]] = (
            focal,
            (float(i["principalPoint"][0]) + width / 2, float(i["principalPoint"][1]) + height / 2),
            [float(k) for k in i["distortionParams"]],
        )
    poses = {p["poseId"]: (rotation(p["pose"]["transform"]["rotation"]),
                           [float(c) for c in p["pose"]["transform"]["center"]])
             for p in data["poses"]}
    squares = scaled = 0.0
    count = 0
    for landmark in data.get("structure", []):
        point = [float(x) for x in landmark["X"]]
        for o in landmark["observations"]:
            view = views[o["observationId"]]
            r, c = poses[view["poseId"]]
            x = [sum(r[a][b] * (point[b] - c[b]) for b in range(3)) for a in range(3)]
            focal, centre, (k1, k2, k3) = cameras[view["intrinsicId"]]
            u, v = x[0] / x[2], x[1] / x[2]
            r2 = u * u + v * v
            d = 1 + r2 * (k1 + r2 * (k2 + r2 * k3))
            error = math.hypot(u * d * focal + centre[0] - float(o["x"][0]),
                               v * d * focal + centre[1] - float(o["x"][1]))
            squares += error * error
            scaled += (error / float(o["scale"])) ** 2
            count += 1
    focal, centre, distortion = next(iter(cameras.values()))
    return {
        "poses": poses,
        "landmarks": len(data.get("structure", [])),
        "observations": count,
        "rms": math.sqrt(squares / count),
        "rms scaled": math.sqrt(scaled / count),
        "focal": focal,
        "centre": centre,
        "k1": distortion[0],
    }


def similarity(source, target):
    """The scale, rotation and translation that bring the points `source` closest to
    `target`, by Horn's quaternion method."""
    n = len(source)
    ms = [sum(p[i] for p in source) / n for i in range(3)]
    mt = [sum(p[i] for p in target) / n for i in range(3)]
    s = [[p[i] - ms[i] for i in range(3)] for p in source]
    t = [[p[i] - mt[i] for i in range(3)] for p in target]
    m = [[sum(a[i] * b[j] for a, b in zip(s, t)) for j in range(3)] for i in range(3)]
    (xx, xy, xz), (yx, yy, yz), (zx, zy, zz) = m
    k = [[xx + yy + zz, yz - zy, zx - xz, xy - yx],
         [yz - zy, xx - yy - zz, xy + yx, zx + xz],
         [zx - xz, xy + yx, -xx + yy - zz, yz + zy],
         [xy - yx, zx + xz, yz + zy, -xx - yy + zz]]
    # The eigenvector of the largest eigenvalue, by powers of the shifted matrix.
    shift = max(sum(abs(v) for v in row) for row in k)
    for i in range(4):
        k[i][i] += shift
    q = [1.0, 0.1, 0.1, 0.1]
    for _ in range(2000):
        q = [sum(k[i][j] * q[j] for j in range(4)) for i in range(4)]
        norm = math.sqrt(sum(v * v for v in q))
        q = [v / norm for v in q]
    w, x, y, z = q
    r = [[1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)],
         [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)],
         [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)]]
    turned = [[sum(r[i][j] * p[j] for j in range(3)) for i in range(3)] for p in s]
    scale = (sum(a[i] * b[i] for a, b in zip(turned, t) for i in range(3))
             / sum(v * v for p in s for v in p))
    offset = [mt[i] - scale * sum(r[i][j] * ms[j] for j in range(3)) for i in range(3)]
    return scale, r, offset


def apart(found, reference):
    """The largest difference of camera position, as a part of the scene's radius, and of
    orientation, in degrees, over the views both have."""
    shared = sorted(found.keys() & reference.keys())
    source = [found[p][1] for p in shared]
    target = [reference[p][1] for p in shared]
    scale, r, offset = similarity(source, target)
    middle = [sum(p[i] for p in target) / len(target) for i in range(3)]
    radius = max(math.dist(p, middle) for p in target)
    position = max(
        math.dist([scale * sum(r[i][j] * a[j] for j in range(3)) + offset[i] for i in range(3)], b)
        for a, b in zip(source, target))
    angle = 0.0
    for pose in shared:
        # World to camera, after the world is turned by r: the found rotation times r's inverse.
        a = [[sum(found[pose][0][i][k] * r[j][k] for k in range(3)) for j in range(3)]
             for i in range(3)]
        b = reference[pose][0]
        trace = sum(a[i][j] * b[i][j] for i in range(3) for j in range(3))
        angle = max(angle, math.degrees(math.acos(max(-1.0, min(1.0, (trace - 1) / 2)))))
    return position / radius, angle


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--set", default="mini6", choices=["mini6", "full"])
    parser.add_argument("--seeds", type=int, default=3)
    options = parser.parse_args()
    out = WORK / options.set
    out.mkdir(parents=True, exist_ok=True)
    scene, tracks = start(options.set)

    reference = None
    header = f"{'':12}{'s':>7}{'MB':>7}{'poses':>6}{'points':>8}{'observ.':>8}{'rms px':>8}" \
             f"{'scaled':>8}{'focal':>9}{'cx':>8}{'cy':>8}{'k1':>9}{'moved':>9}{'turned':>8}"
    print(header)
    for seed in [5489, *range(1, options.seeds)]:
        for side in ("upstream", "port"):
            result = out / f"{side}-{seed}.sfm"
            arguments = ["--input", scene, "--tracksFilename", tracks, "--output", result,
                         "--randomSeed", seed]
            if side == "upstream":
                command, env = upstream("sfmExpanding", *arguments), ENVIRONMENT
            else:
                command, env = [str(PORT), "sfmExpanding", *map(str, arguments)], None
            seconds, memory = run(command, out / f"{side}-{seed}.log", env)
            m = measures(result)
            reference = reference or m
            moved, turned = apart(m["poses"], reference["poses"])
            print(f"{side:8}{seed:>4}{seconds:7.2f}{memory:7.0f}{len(m['poses']):6}"
                  f"{m['landmarks']:8}{m['observations']:8}{m['rms']:8.3f}{m['rms scaled']:8.4f}"
                  f"{m['focal']:9.2f}{m['centre'][0]:8.1f}{m['centre'][1]:8.1f}{m['k1']:9.5f}"
                  f"{moved:9.5f}{turned:8.3f}", flush=True)


if __name__ == "__main__":
    main()
