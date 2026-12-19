#!/usr/bin/env python3
"""Compares the port's camera models with upstream's: the pixel of a point, and the ray of a
pixel, for every model with every distortion and undistortion, on random points.

Needs the baseline; baseline/camera_project.cpp is built here against it.

    cargo build --release -p av-camera --example project
    python3 -I baseline/compare_projection.py
"""

import math
import pathlib
import random
import shlex
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASELINE = ROOT / "tmp" / "baseline"
BUILD = BASELINE / "build" / "aliceVision_build"
WORK = ROOT / "tmp" / "compare_projection"
DRIVER = WORK / "camera_project"
PORT = ROOT / "tmp" / "target" / "release" / "examples" / "project"

DISTORTIONS = {
    "none": [],
    "radialk1": [-0.1],
    "radialk3": [-0.1, 0.02, -0.003],
    "radialk3pt": [-0.1, 0.02, -0.003],
    "brown": [-0.1, 0.02, -0.003, 0.001, -0.002],
    "fisheye": [0.02, -0.01, 0.003, -0.001],
    "fisheye1": [0.8],
}
UNDISTORTIONS = {
    "radialk3": [-0.1, 0.02, -0.003],
    "3deanamorphic4": [0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2, 1.02, 0.98],
    "3declassicld": [0.05, 1.1, 0.01, -0.02, 0.004],
    "3deradial4": [0.05, 0.004, -0.003, -0.01, 0.002, 0.001, 0.3, 0.02],
}
POINTS = 500
WIDTH, HEIGHT = 4000, 3000


def cameras():
    for distortion in DISTORTIONS:
        yield "pinhole", distortion, "none"
        yield "equidistant", distortion, "none"
    for undistortion in UNDISTORTIONS:
        yield "pinhole", "none", undistortion
        yield "pinhole", "radialk3", undistortion
    yield "equirectangular", "none", "none"


def cases(model, distortion, undistortion, generator):
    """The lines of one camera."""
    for number in range(POINTS):
        scale = generator.uniform(1500, 3000)
        scales = [scale, scale * generator.choice([1.0, 1.02])]
        if model == "equidistant":
            scales = [scale, scale]
        if model == "equirectangular":
            scales = [WIDTH / (2 * math.pi), HEIGHT / math.pi]
        d = [v * generator.uniform(0.2, 1.0) for v in DISTORTIONS[distortion]]
        u = UNDISTORTIONS.get(undistortion, [])
        values = [WIDTH, HEIGHT, 6.17, 4.55, *scales,
                  generator.uniform(-40, 40), generator.uniform(-40, 40),
                  generator.uniform(-30, 30), generator.uniform(-30, 30),
                  generator.choice([1.0, 1.3, 2.0]), generator.randrange(2),
                  # An equidistant camera's image circle.
                  generator.uniform(1000, 1800),
                  len(d), *d, len(u), *u]
        if number == 0:
            # On the axis, where the fisheye models have a case of their own.
            point = [0.0, 0.0, 2.0]
        elif model == "equirectangular":
            point = [generator.uniform(-3, 3) for _ in range(3)]
        else:
            depth = generator.uniform(1, 10)
            point = [depth * generator.uniform(-0.6, 0.6), depth * generator.uniform(-0.45, 0.45), depth]
        pixel = [generator.uniform(200, WIDTH - 200), generator.uniform(200, HEIGHT - 200)]
        yield " ".join([model, distortion, undistortion] + [repr(v) for v in values + point + pixel])


def build_driver():
    """Compiles camera_project.cpp with the flags and libraries of upstream's own camera test."""
    source = ROOT / "baseline" / "camera_project.cpp"
    if DRIVER.exists() and DRIVER.stat().st_mtime > source.stat().st_mtime:
        return
    WORK.mkdir(parents=True, exist_ok=True)
    test = BUILD / "src" / "aliceVision" / "camera" / "CMakeFiles" / "aliceVision_test_camera_intrinsicProjection.dir"
    flags = {}
    for line in (test / "flags.make").read_text().splitlines():
        if " = " in line and not line.startswith("#"):
            key, value = line.split(" = ", 1)
            flags[key] = shlex.split(value)
    object_file = DRIVER.with_suffix(".o")
    subprocess.run(["/usr/bin/clang++", *flags["CXX_DEFINES"], *flags["CXX_INCLUDES"], *flags["CXX_FLAGS"], "-w",
                    "-c", str(source), "-o", str(object_file)], check=True)
    words = shlex.split((test / "link.txt").read_text())
    command = [words[0], str(object_file)]
    skip = False
    for word in words[1:]:
        if skip:
            skip = False
        elif word == "-o":
            command += ["-o", str(DRIVER)]
            skip = True
        elif not word.endswith(".o") and "unit_test_framework" not in word:
            command.append(word)
    subprocess.run(command, cwd=test.parents[1], check=True)


def run(program, lines):
    found = subprocess.run([str(program)], input="\n".join(lines) + "\n", capture_output=True, text=True, timeout=60)
    if found.returncode != 0:
        sys.exit(f"{program} failed:\n{found.stderr}")
    # Upstream's libraries log to the same stream.
    return [[float(v) for v in line.split()] for line in found.stdout.splitlines() if not line.startswith("[")]


def worst(a, b):
    """The largest difference, relative to the value if that is above 1. Results that are not
    numbers on both sides agree."""
    largest = 0.0
    for x, y in zip(a, b):
        if math.isfinite(x) and math.isfinite(y):
            largest = max(largest, abs(x - y) / max(1.0, abs(x)))
        elif not (math.isnan(x) and math.isnan(y)) and x != y:
            return math.inf
    return largest


def main():
    build_driver()
    generator = random.Random(1)
    agreeing = total = 0
    print(f"{'camera':45}{'pixel':>10}{'ray':>10}")
    for camera in cameras():
        lines = list(cases(*camera, generator))
        upstream, port = run(DRIVER, lines), run(PORT, lines)
        assert len(upstream) == len(port) == len(lines)
        pixel = max(worst(a[:2], b[:2]) for a, b in zip(upstream, port))
        ray = max(worst(a[2:], b[2:]) for a, b in zip(upstream, port))
        total += 1
        # Brown's model is removed by an iteration that stops at 1e-8, so rays through it can
        # differ by more than rounding.
        agreeing += pixel < 1e-10 and ray < (1e-8 if "brown" in camera else 1e-10)
        print(f"{' '.join(camera):45}{pixel:10.1e}{ray:10.1e}")
    print(f"{agreeing} of {total} cameras agree")
    sys.exit(0 if agreeing == total else 1)


if __name__ == "__main__":
    main()
