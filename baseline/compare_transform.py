#!/usr/bin/env python3
"""Compares the port's sfmTransform and sfmColorizing with the baseline's on one scene.

Every method and option must move the scene as upstream's does; the largest difference of any
rotation, centre or point is printed, relative to the size of the scene. The cases where the
port differs on purpose (see docs/agents/upstream-quirks.md) say so. Colors must be equal.

Cases with GPS, markers and depths are made from the scene: GPS positions from its camera
centres, moved by a known similarity with noise; markers from some of its landmarks.

Usage: python3 -I baseline/compare_transform.py [--scene file.sfm --tracks tracks.json]
(by default the six views of baseline/reference_chain.sh, and `cargo build --release`)
"""
import argparse
import json
import math
import random
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "tmp/baseline"
INSTALL = BASE / "install"
PORT = ROOT / "target/release/alicevision"
WORK = ROOT / "tmp/compare_transform"
ENVIRONMENT = {"HOME": str(BASE / "home"), "TMPDIR": str(BASE / "tmpdir"),
               "ALICEVISION_ROOT": str(INSTALL)}


def run(program, side, out, arguments):
    if side == "upstream":
        command, env = [str(INSTALL / "bin" / f"aliceVision_{program}")], ENVIRONMENT
    else:
        command, env = [str(PORT), program], None
    out.unlink(missing_ok=True)
    with open(out.with_suffix(".log"), "w") as log:
        code = subprocess.run(["/usr/bin/time", "-l", *command, *map(str, arguments),
                               "--output", str(out)], stdout=log, stderr=log, env=env).returncode
    return code == 0 and out.exists()


def numbers(values):
    return [float(v) for v in values]


def scene(path):
    data = json.loads(path.read_text())
    poses = {p["poseId"]: (numbers(p["pose"]["transform"]["rotation"]),
                           numbers(p["pose"]["transform"]["center"])) for p in data["poses"]}
    points = {l["landmarkId"]: numbers(l["X"]) for l in data.get("structure", [])}
    colors = {l["landmarkId"]: l["color"] for l in data.get("structure", [])}
    return poses, points, colors


def shifted(found):
    """The scene moved so that the mean camera centre is at the origin."""
    poses, points, colors = found
    middle = [sum(c[i] for _, c in poses.values()) / len(poses) for i in range(3)]
    move = lambda p: [x - m for x, m in zip(p, middle)]
    return ({k: (r, move(c)) for k, (r, c) in poses.items()},
            {k: move(p) for k, p in points.items()}, colors)


def size_of(found):
    """The largest distance of a camera from the cameras' mean."""
    return max(math.hypot(*c) for _, c in shifted(found)[0].values())


def difference(a, b):
    """The largest difference of rotations, and of centres and points relative to the
    cameras' spread; or a word if the two do not hold the same."""
    if a[0].keys() != b[0].keys() or a[1].keys() != b[1].keys():
        return "OTHER VIEWS OR POINTS"
    size = size_of(a) or 1.0
    rotation = max(abs(x - y) for p in a[0] for x, y in zip(a[0][p][0], b[0][p][0]))
    centre = max(math.dist(a[0][p][1], b[0][p][1]) for p in a[0]) / size
    point = max((math.dist(a[1][p], b[1][p]) for p in a[1]), default=0.0) / size
    return f"rotation {rotation:.1e}  centres {centre:.1e}  points {point:.1e}"


def with_gps(source, target):
    """The scene with GPS positions made from its cameras: 50 m for one unit, noisy, and one
    of them far off."""
    data = json.loads(source.read_text())
    centres = {p["poseId"]: numbers(p["pose"]["transform"]["center"]) for p in data["poses"]}
    noise = random.Random(1)
    for k, view in enumerate(data["views"]):
        if view["poseId"] not in centres:
            continue
        x, y, z = centres[view["poseId"]]
        far = 0.01 if k == 3 else 0.0
        degrees = lambda value: f"{int(value)}, {int(value * 60) % 60}, {value * 3600 % 60:.6f}"
        view.setdefault("metadata", {}).update({
            "GPS:Latitude": degrees(45.0 + 50 * z / 111000 + noise.gauss(0, 2e-6) + far),
            "GPS:LatitudeRef": "N",
            "GPS:Longitude": degrees(7.0 + 50 * x / 78700 + noise.gauss(0, 2e-6)),
            "GPS:LongitudeRef": "E",
            "GPS:Altitude": f"{500 - 50 * y + noise.gauss(0, 0.2):.6f}",
            "GPS:AltitudeRef": "0",
        })
    target.write_text(json.dumps(data))


def with_markers(source, target):
    """The scene with three of its landmarks as markers 1, 2 and 3."""
    data = json.loads(source.read_text())
    for number, k in enumerate((10, 200, 3000), 1):
        data["structure"][k]["descType"] = "cctag3"
        data["structure"][k]["color"] = [str(number), "0", "0"]
    target.write_text(json.dumps(data))


def with_depths(source, tracks, target):
    """The tracks with a depth at every observation of a landmark: 3 times what the scene has,
    noisy."""
    data = json.loads(source.read_text())
    poses = {p["poseId"]: (numbers(p["pose"]["transform"]["rotation"]),
                           numbers(p["pose"]["transform"]["center"])) for p in data["poses"]}
    view_pose = {v["viewId"]: v["poseId"] for v in data["views"]}
    seen = {}
    for landmark in data["structure"]:
        point = numbers(landmark["X"])
        for observation in landmark["observations"]:
            rotation, centre = poses[view_pose[observation["observationId"]]]
            # The rotation is listed column by column: the third row is every third value.
            depth = sum(rotation[2 + 3 * i] * (point[i] - centre[i]) for i in range(3))
            seen[(int(observation["observationId"]), int(observation["featureId"]))] = depth
    noise = random.Random(2)
    stored = json.loads(tracks.read_text())
    for _, track in stored:
        for view, item in track["featPerView"]:
            depth = seen.get((view, item["featureId"]))
            if depth is not None:
                item["depth"] = 3 * depth * (1 + noise.gauss(0, 0.01))
    target.write_text(json.dumps(stored))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scene", type=Path,
                        default=BASE / "reference/mini6/chain/expanded.sfm")
    parser.add_argument("--tracks", type=Path,
                        default=BASE / "reference/mini6/chain/tracks.json",
                        help="the tracks the scene was built from")
    options = parser.parse_args()
    WORK.mkdir(parents=True, exist_ok=True)
    base = options.scene.resolve()
    gps, markers = WORK / "gps.sfm", WORK / "markers.sfm"
    with_gps(base, gps)
    with_markers(base, markers)
    depths = WORK / "depth-tracks.json"
    with_depths(base, options.tracks.resolve(), depths)
    data = json.loads(base.read_text())
    image = Path(data["views"][2]["path"]).name
    view = data["views"][4]["viewId"]

    cases = {
        "identity": (base, ["--method", "transformation"]),
        "axis": (base, ["--method", "transformation", "--transformation", "1,2,0.5;30;2.5"]),
        "gizmo": (base, ["--method", "manual", "--manualTransform", "1,2,3,10,20,30,2"]),
        "auto": (base, ["--method", "auto"]),
        "from-cameras": (base, []),
        "x-axis": (base, ["--method", "auto_from_cameras_x_axis"]),
        "x-axis-facing": (base, ["--method", "auto_from_cameras_x_axis",
                                 "--transformation", view]),
        "from-landmarks": (base, ["--method", "auto_from_landmarks", "-d", "sift"]),
        "single-camera": (base, ["--method", "from_single_camera", "--transformation", view]),
        "by-name": (base, ["--method", "from_single_camera", "--transformation", f".*{image}"]),
        "center-camera": (base, ["--method", "from_center_camera"]),
        "ground": (base, ["--method", "align_ground"]),
        "no-rotation": (base, ["--method", "auto", "--applyRotation", "False", "--scale", "3"]),
        "no-scale": (base, ["--method", "auto", "--applyScale", "False"]),
        "no-translation": (base, ["--method", "auto", "--applyTranslation", "False"]),
        "gps": (gps, ["--method", "from_gps", "-d", "sift"]),
        "auto-gps": (gps, ["--method", "auto"]),
        "markers": (markers, ["--method", "from_markers", "-d", "cctag3", "--markers",
                              "1:0,0,0", "2:1,0,0", "3:0,0,1"]),
        "one-marker": (markers, ["--method", "from_markers", "-d", "cctag3",
                                 "--markers", "2:5,6,7"]),
        "depths": (base, ["--method", "from_depthmaps", "--tracksFile", depths]),
    }
    purposely = {
        "x-axis": "upstream faces the last view, not the middle one",
        "x-axis-facing": "upstream leaves the cameras off the origin; compared without that",
        "from-landmarks": "upstream takes no principal axes",
        "gps": "upstream's optimiser stops short of the least squares",
        "auto-gps": "as gps, where the scene has GPS positions",
        "depths": "upstream's median is off by one for an odd count",
    }
    for name, (source, arguments) in cases.items():
        outs = {side: WORK / f"{name}-{side}.sfm" for side in ("upstream", "port")}
        ok = {side: run("sfmTransform", side, out, ["--input", source, *arguments])
              for side, out in outs.items()}
        if not all(ok.values()):
            print(f"{name:16} ran: {ok}")
            continue
        note = f"  (on purpose: {purposely[name]})" if name in purposely else ""
        a, b = scene(outs["upstream"]), scene(outs["port"])
        if name == "x-axis-facing":
            a, b = shifted(a), shifted(b)
        if name == "from-landmarks":
            note += f"; sizes agree to {abs(size_of(b) / size_of(a) - 1):.1e}"
        print(f"{name:16} {difference(a, b)}{note}")

    outs = {side: WORK / f"color-{side}.sfm" for side in ("upstream", "port")}
    for side, out in outs.items():
        run("sfmColorizing", side, out, ["--input", base])
    a, b = scene(outs["upstream"])[2], scene(outs["port"])[2]
    print(f"{'colors':16} {len(a)} / {len(b)} points, differing {sum(a[k] != b.get(k) for k in a)}")


if __name__ == "__main__":
    main()
