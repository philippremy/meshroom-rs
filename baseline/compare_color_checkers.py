"""Compares what colorCheckerDetection finds and what colorCheckerCorrection makes of it with
OpenCV's own modules, on made-up pictures. Needs Python with numpy and opencv-python-headless
(from PyPI; tried with 5.1.0): python3 -I baseline/compare_color_checkers.py [image...]
Images that are given are looked at, too.

The corners are compared with the true ones, for OpenCV's search depends on rounding: which corners
count as beside a line through them. With OpenCV's rounding (single precision, on arm64 with fused
multiply-add) and its choice of corners, ours are within 0.03 pixels of its own."""

import json
import pathlib
import subprocess
import sys

import cv2
import numpy as np

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORK = ROOT / "tmp/compare-color-checkers"
CLASSIC = np.array([
    [115, 82, 68], [194, 150, 130], [98, 122, 157], [87, 108, 67], [133, 128, 177], [103, 189, 170],
    [214, 126, 44], [80, 91, 166], [193, 90, 99], [94, 60, 108], [157, 188, 64], [224, 163, 46],
    [56, 61, 150], [70, 148, 73], [175, 54, 60], [231, 199, 31], [187, 86, 149], [8, 133, 161],
    [243, 243, 242], [200, 200, 200], [160, 160, 160], [122, 122, 121], [85, 85, 85], [52, 52, 52],
]) / 255
KINDS = {"mcc24": 0, "sg140": 1, "vinyl18": 2}


def linear(v):
    return np.where(v <= 0.04045, v / 12.92, ((np.maximum(v, 0) + 0.055) / 1.055) ** 2.4)


def encoded(v):
    return np.where(v <= 0.0031308, v * 12.92, 1.055 * np.maximum(v, 0) ** (1 / 2.4) - 0.055)


def chart():
    """A classic chart, 40 pixels per unit, with its frame."""
    out = np.full((int(12.75 * 40), int(18.25 * 40), 3), 0.08)
    for k, color in enumerate(CLASSIC):
        x, y = ((np.array([k % 6, k // 6]) * 2.75 + 1.0) * 40).astype(int)
        out[y:y + 100, x:x + 100] = color
    return out


def picture(random, size, charts, noise, camera):
    width, height = size
    y, x = np.mgrid[0:height, 0:width]
    out = np.stack([0.5 + 0.2 * np.sin(x / 97 + c) * np.cos(y / 71) for c in range(3)], -1)
    # Things that are no charts.
    for _ in range(12):
        a, b = random.integers(0, [width, height]), random.integers(20, 120, 2)
        cv2.rectangle(out, a.tolist(), (a + b).tolist(), random.uniform(0, 1, 3).tolist(), -1)
    made = chart()
    h, w = made.shape[:2]
    for corners in charts:
        to = cv2.getPerspectiveTransform(np.float32([[0, 0], [w, 0], [w, h], [0, h]]), np.float32(corners))
        seen = cv2.warpPerspective(made, to, size, flags=cv2.INTER_AREA)
        inside = cv2.warpPerspective(np.ones((h, w)), to, size)[..., None]
        out = np.where(inside > 0.5, seen, out)
    out = encoded(np.clip(linear(out) @ camera, 0, 1))
    out = cv2.GaussianBlur(out, (0, 0), 0.8) + random.normal(0, noise, out.shape)
    return np.clip(out, 0, 1)


def pictures():
    random = np.random.default_rng(5)
    found = {}
    for k in range(24):
        size = [(1500, 1100), (800, 600), (1000, 1400), (2400, 1600)][k % 4]
        count = 2 if k % 6 == 5 else 1
        charts = []
        for n in range(count):
            middle = np.array(size) * ([0.5, 0.5] if count == 1 else [[0.5, 0.25], [0.5, 0.75]][n])
            wide = min(size) * random.uniform(0.25, 0.42) / count
            angle = random.uniform(0, 2 * np.pi)
            turn = np.array([[np.cos(angle), -np.sin(angle)], [np.sin(angle), np.cos(angle)]])
            corners = np.array([[-1, -0.7], [1, -0.7], [1, 0.7], [-1, 0.7]]) * wide
            charts.append(middle + corners @ turn.T + random.uniform(-0.06, 0.06, (4, 2)) * wide)
        camera = np.eye(3) * random.uniform(0.6, 1.0, 3) + random.uniform(-0.05, 0.08, (3, 3))
        found[f"made{k:02}"] = (picture(random, size, charts, random.uniform(0.002, 0.02), camera), charts)
    return found


def box(corners):
    """Where the chart is for OpenCV, a bit within the frame."""
    outer = np.float32([[0, 0], [18.25, 0], [18.25, 12.75], [0, 12.75]])
    inner = np.float64([[[0.75, 0.75], [17.5, 0.75], [17.5, 12], [0.75, 12]]])
    return cv2.perspectiveTransform(inner, cv2.getPerspectiveTransform(outer, np.float32(corners)))[0]


def off(found, charts):
    """How far the farthest corner is off, for each chart, as a part of a patch's side."""
    out = []
    for corners in map(box, charts):
        side = np.linalg.norm(corners[1] - corners[0]) * 2.5 / 16.75
        out.append(min((np.abs(f - corners).max() / side for f in found), default=np.inf))
    return out


def of_opencv(pixels, kind, most):
    image = np.clip(np.trunc(pixels[..., 2::-1] * np.float32(255)), 0, 255).astype(np.uint8)
    detector = cv2.mcc.CCheckerDetector.create()
    detector.setColorChartType(KINDS[kind])
    if not detector.process(np.ascontiguousarray(image), nc=most):
        return []
    return [np.array(c.getBox()) for c in detector.getListColorChecker()]


def main():
    WORK.mkdir(parents=True, exist_ok=True)
    made = pictures()
    images = {name: (pixels, "mcc24", len(charts)) for name, (pixels, charts) in made.items()}
    for path in sys.argv[1:]:
        given = cv2.imread(path, cv2.IMREAD_COLOR)[..., ::-1] / 255
        images[pathlib.Path(path).stem.replace(" ", "-")] = (given, "mcc24", 1)
    lines = []
    for name, (pixels, kind, most) in images.items():
        h, w = pixels.shape[:2]
        pixels = np.dstack([pixels, np.ones((h, w))]).astype(np.float32)
        images[name] = (pixels, kind, most)
        pixels.tofile(WORK / f"{name}.in")
        lines.append(f"{name} {w} {h} {kind} {most}\n")
    (WORK / "images.txt").write_text("".join(lines))

    random = np.random.default_rng(7)
    cameras = [np.eye(3) * random.uniform(0.3, 1.1, 3) + random.uniform(-0.1, 0.15, (3, 3)) for _ in range(40)]
    colors = [encoded(np.maximum(linear(CLASSIC) @ m, 0) * random.normal(1, 0.02, (24, 3))) for m in cameras]
    np.array(colors, np.float64).tofile(WORK / "colors.in")
    subprocess.run(["cargo", "run", "--release", "-q", "-p", "av-calibration", "--example", "color_checkers", "--",
                    str(WORK)], cwd=ROOT, check=True)

    failed = False
    all_ours, all_theirs = [], []
    for name, (pixels, kind, most) in images.items():
        expected = of_opencv(pixels, kind, most)
        ours = json.loads((WORK / f"{name}.json").read_text())["checkers"]
        ours = [np.array([[float(p["x"]), float(p["y"])] for p in c["positions"]]) for c in ours]
        if name not in made:
            print(f"    {name}: {[c.round().tolist() for c in ours]}, by OpenCV {[c.round().tolist() for c in expected]}")
            continue
        a, b = off(ours, made[name][1]), off(expected, made[name][1])
        all_ours += a
        all_theirs += b
        # What is measured is the middle half of each patch.
        good = all(x < 0.25 or not y < 0.25 for x, y in zip(a, b))
        failed |= not good
        shown = [", ".join(f"{100 * v:.0f} %" for v in values) for values in (a, b)]
        print(f"{'ok ' if good else 'BAD'} {name}: corners off by {shown[0]} of a patch, OpenCV's by {shown[1]}")
    ours, theirs = np.median(all_ours), np.median(all_theirs)
    good = ours < 1.1 * theirs
    failed |= not good
    print(f"{'ok ' if good else 'BAD'} usually {100 * ours:.1f} %, OpenCV {100 * theirs:.1f} %")

    matrices = np.fromfile(WORK / "matrices.out", np.float64).reshape(-1, 3, 3)
    worst = 0
    for made, matrix in zip(colors, matrices):
        model = cv2.ccm.ColorCorrectionModel(linear(made).reshape(24, 1, 3), cv2.ccm.COLORCHECKER_MACBETH)
        model.setLinearization(cv2.ccm.LINEARIZATION_IDENTITY)
        model.compute()
        worst = max(worst, np.abs(model.getColorCorrectionMatrix() - matrix).max())
    good = worst < 1e-6
    failed |= not good
    print(f"{'ok ' if good else 'BAD'} {len(colors)} corrections, at most {worst:.2g} off")
    sys.exit(failed)


main()
