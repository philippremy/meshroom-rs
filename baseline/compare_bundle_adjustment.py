#!/usr/bin/env python3
"""Compares one bundle adjustment of the port's solver with upstream's.

Both are given the same scene and set up as sfmExpanding sets its own up. Upstream's side is
baseline/bundle_adjust.cpp, built here against the baseline; the port's is the bundle_adjust
example of av-sfm. Needs the baseline, the reference outputs and, for the 41 views, two scenes of
all Monstree images in tmp/compare_bundle_adjustment/run41: bootstrap.usda, the port's chain up
to sfmBootstrapping, and sfm.sfm, what upstream's sfmExpanding makes of that.

    cargo build --release && cargo build --release -p av-sfm --example bundle_adjust

    python3 -I baseline/compare_bundle_adjustment.py [case ...]
"""

import json
import math
import os
import pathlib
import random
import shlex
import struct
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASELINE = ROOT / "tmp" / "baseline"
BUILD = BASELINE / "build" / "aliceVision_build"
WORK = ROOT / "tmp" / "compare_bundle_adjustment"
DRIVER = WORK / "driver" / "bundle_adjust"
PORT = ROOT / "tmp" / "target" / "release" / "examples" / "bundle_adjust"
PORT_PROGRAMS = ROOT / "tmp" / "target" / "release" / "alicevision"

# name: (scene it is made from, how it is disturbed)
SCENES = {
    "bootstrap6": (BASELINE / "reference" / "mini6" / "chain" / "bootstrap.usda", None),
    "bootstrap41": (WORK / "run41" / "bootstrap.usda", None),
    "final6": (BASELINE / "reference" / "mini6" / "sfm.sfm", None),
    "final41": (WORK / "run41" / "sfm.sfm", None),
    # Far from the solution, so that steps are rejected.
    "disturbed6": (BASELINE / "reference" / "mini6" / "sfm.sfm", {"noise": 0.02}),
    "disturbed41": (WORK / "run41" / "sfm.sfm", {"noise": 0.02}),
    "far41": (WORK / "run41" / "sfm.sfm", {"noise": 0.2}),
    # A wrong focal length prior, whose bounds keep the solver from the true one.
    "prior41": (WORK / "run41" / "sfm.sfm", {"noise": 0.02, "prior": 5.5}),
}

# So far from the solution, points pass close to cameras' planes and the adjustment is badly
# posed: upstream itself goes another way after a few iterations when its points move in their
# thirteenth digit, or with another number of threads. Only the iterations up to there are
# compared.
COMPARED = {"far41": 5}


def environment():
    return {
        "HOME": str(BASELINE / "home"),
        "TMPDIR": str(BASELINE / "tmpdir"),
        "ALICEVISION_ROOT": str(BASELINE / "install"),
    }


def build_driver():
    """Compiles bundle_adjust.cpp with the flags and libraries of upstream's own test."""
    source = ROOT / "baseline" / "bundle_adjust.cpp"
    if DRIVER.exists() and DRIVER.stat().st_mtime > source.stat().st_mtime:
        return
    DRIVER.parent.mkdir(parents=True, exist_ok=True)
    flags = {}
    sfm = BUILD / "src" / "aliceVision" / "sfm"
    for line in (sfm / "CMakeFiles" / "aliceVision_sfm_bundle.dir" / "flags.make").read_text().splitlines():
        if " = " in line and not line.startswith("#"):
            key, value = line.split(" = ", 1)
            flags[key] = shlex.split(value)
    compiler = "/usr/bin/clang++"
    object_file = DRIVER.with_suffix(".o")
    subprocess.run([compiler, *flags["CXX_DEFINES"], *flags["CXX_INCLUDES"], *flags["CXX_FLAGS"], "-w",
                    "-c", str(source), "-o", str(object_file)], check=True)
    link = next(BUILD.glob("src/**/aliceVision_test_sfm_bundleAdjustment.dir/link.txt"))
    words = shlex.split(link.read_text())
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
    command += [str(BUILD / "Darwin-arm64/aliceVision_sfmDataIO.framework/Versions/A/aliceVision_sfmDataIO"),
                str(BASELINE / "install/lib/libomp.dylib")]
    subprocess.run(command, cwd=link.parents[2], check=True)


def rodrigues(w):
    angle = math.sqrt(sum(v * v for v in w))
    x, y, z = (v / angle for v in w)
    c, s = math.cos(angle), math.sin(angle)
    return [[c + x * x * (1 - c), x * y * (1 - c) - z * s, x * z * (1 - c) + y * s],
            [y * x * (1 - c) + z * s, c + y * y * (1 - c), y * z * (1 - c) - x * s],
            [z * x * (1 - c) - y * s, z * y * (1 - c) + x * s, c + z * z * (1 - c)]]


def disturb(scene, noise, prior=None):
    """Moves the points and cameras and forgets the refined intrinsics."""
    generator = random.Random(1)

    def moved(values):
        return [repr(float(v) + generator.gauss(0, noise)) for v in values]

    for landmark in scene["structure"]:
        landmark["X"] = moved(landmark["X"])
    for pose in scene["poses"]:
        transform = pose["pose"]["transform"]
        turn = rodrigues([generator.gauss(0, noise / 2) for _ in range(3)])
        rotation = [float(v) for v in transform["rotation"]]
        # A small turn of a rotation is one in either storage order.
        transform["rotation"] = [repr(sum(turn[i][k] * rotation[3 * k + j] for k in range(3)))
                                 for i in range(3) for j in range(3)]
        transform["center"] = moved(transform["center"])
    for intrinsic in scene["intrinsics"]:
        if prior is not None:
            intrinsic["initialFocalLength"] = repr(prior)
            intrinsic["focalLength"] = repr(prior)
        else:
            intrinsic["focalLength"] = intrinsic["initialFocalLength"]
        intrinsic["principalPoint"] = ["0", "0"]
        intrinsic["distortionParams"] = ["0"] * len(intrinsic["distortionParams"])


def scene(name):
    """The input of a case, written once, for both sides to read."""
    source, disturbance = SCENES[name]
    path = WORK / "scenes" / f"{name}.sfm"
    path.parent.mkdir(parents=True, exist_ok=True)
    if source.suffix != ".sfm":
        link = WORK / "bin" / "aliceVision_convertSfMFormat"
        link.parent.mkdir(parents=True, exist_ok=True)
        if not link.exists():
            link.symlink_to(PORT_PROGRAMS)
        # Landmarks of describer types not named are dropped.
        subprocess.run([link, "-i", source, "-o", path, "--describerTypes", "dspsift,sift"], check=True, capture_output=True)
        return path
    if disturbance is None:
        path.write_bytes(source.read_bytes())
    else:
        loaded = json.loads(source.read_text())
        disturb(loaded, **disturbance)
        path.write_text(json.dumps(loaded))
    return path


def read_dump(path):
    """The rows of a Jacobian dump: {column: value} and the residual of each."""
    data = path.read_bytes()
    rows, columns, count = struct.unpack_from("<3Q", data, 0)
    at = 24
    offsets = struct.unpack_from(f"<{rows + 1}i", data, at)
    at += 4 * (rows + 1)
    indices = struct.unpack_from(f"<{count}i", data, at)
    at += 4 * count
    values = struct.unpack_from(f"<{count}d", data, at)
    at += 8 * count
    residuals = struct.unpack_from(f"<{rows}d", data, at)
    return rows, columns, offsets, indices, values, residuals


def jacobian_difference(upstream, port):
    """The largest difference between two dumps, relative to the row it is in."""
    a, b = read_dump(upstream), read_dump(port)
    if a[:2] != b[:2]:
        return f"sizes differ: {a[:2]} and {b[:2]}"
    worst_jacobian, worst_residual = 0.0, 0.0
    for row in range(a[0]):
        entries = []
        for _, _, offsets, indices, values, _ in (a, b):
            span = range(offsets[row], offsets[row + 1])
            entries.append({indices[i]: values[i] for i in span})
        scale = max(1.0, max(map(abs, entries[0].values()), default=0.0))
        for column in entries[0].keys() | entries[1].keys():
            difference = abs(entries[0].get(column, 0.0) - entries[1].get(column, 0.0))
            worst_jacobian = max(worst_jacobian, difference / scale)
        worst_residual = max(worst_residual, abs(a[5][row] - b[5][row]) / max(1.0, abs(a[5][row])))
    return f"residuals {worst_residual:.1e}, jacobian {worst_jacobian:.1e} ({a[0]} x {a[1]})"


def run(command, **options):
    found = subprocess.run([str(v) for v in command], capture_output=True, text=True, **options)
    if found.returncode != 0:
        sys.exit(f"{command[0]} failed:\n{found.stdout}\n{found.stderr}")
    iterations, rest = [], {}
    for line in found.stdout.splitlines():
        words = line.split()
        if words and words[0] == "iteration":
            fields = dict(zip(words[2::2], map(float, words[3::2])))
            iterations.append(fields)
        elif words and words[0] == "termination":
            rest["termination"] = words[1].rstrip(":")
            rest["message"] = line.split(": ", 1)[1]
        elif words and words[0] == "residuals":
            rest.update(zip(words[0::2], map(float, words[1::2])))
    return iterations, rest


def relative(a, b):
    return abs(a - b) / max(abs(a), abs(b), 1e-300)


def numbers(value, path="", found=None):
    """Every number of a scene, by where it is."""
    found = {} if found is None else found
    if isinstance(value, dict):
        for key, child in value.items():
            numbers(child, f"{path}/{key}", found)
    elif isinstance(value, list):
        for index, child in enumerate(value):
            numbers(child, f"{path}/{index}", found)
    else:
        try:
            found[path] = float(value)
        except (TypeError, ValueError):
            pass
    return found


def scene_difference(upstream, port):
    """The largest differences of the refined values: rotations, centres, points, intrinsics."""
    a, b = (numbers(json.loads(p.read_text())) for p in (upstream, port))
    worst = {"rotation": 0.0, "center": 0.0, "X": 0.0, "focalLength": 0.0, "principalPoint": 0.0, "distortionParams": 0.0}
    for path, value in a.items():
        for kind in worst:
            if f"/{kind}" in path:
                worst[kind] = max(worst[kind], abs(value - b.get(path, math.inf)))
    return " ".join(f"{kind} {value:.1e}" for kind, value in worst.items())


def compare(name):
    path = scene(name)
    out = WORK / "out" / name
    out.mkdir(parents=True, exist_ok=True)
    reference, reference_end = run([DRIVER, path, out / "upstream.sfm", 1, out / "upstream.jacobian"], env=environment())
    ported, ported_end = run([PORT, path, out / "port.sfm", 1, out / "port.jacobian"])

    print(f"== {name}: {int(reference_end['residuals']) // 2} observations")
    print(f"   start: {jacobian_difference(out / 'upstream.jacobian', out / 'port.jacobian')}")
    kept = COMPARED.get(name)
    compared, compared_ported = reference[:kept], ported[:kept]
    same = [(a["valid"], a["successful"]) for a in compared] == [(a["valid"], a["successful"]) for a in compared_ported]
    worst = max((relative(a["cost"], b["cost"]) for a, b in zip(compared, compared_ported)), default=0.0)
    rejected = sum(1 for a in reference[1:] if not a["successful"])
    if kept:
        print(f"   badly posed: compared up to iteration {kept - 1} only")
    print(f"   iterations: upstream {len(reference) - 1} ({rejected} rejected), port {len(ported) - 1}; "
          f"accepted and rejected {'alike' if same else 'DIFFERENTLY'}; costs within {worst:.1e}")
    reference, ported = compared, compared_ported
    for key in ("radius", "quality", "gradient", "step"):
        print(f"     {key} within {max((relative(a[key], b[key]) for a, b in zip(reference[1:], ported[1:])), default=0.0):.1e}", end="")
    print()
    print(f"   end: {reference_end['termination']} and {ported_end['termination']}, "
          f"cost {reference_end['final']:.12g} and {ported_end['final']:.12g}")
    print(f"   scenes: {scene_difference(out / 'upstream.sfm', out / 'port.sfm')}")
    if not same or worst > 1e-8 or reference_end["termination"] != ported_end["termination"]:
        for index in range(max(len(reference), len(ported))):
            a = reference[index] if index < len(reference) else None
            b = ported[index] if index < len(ported) else None
            print("     ", index, *(f"{v['cost']:.12g} r={v['radius']:.3g} s={int(v['successful'])}" if v else "-"
                                    for v in (a, b)), sep="  ")
        print(f"      upstream: {reference_end['message']}\n      port:     {ported_end['message']}")
        return False
    return True


def main():
    build_driver()
    names = sys.argv[1:] or list(SCENES)
    agreeing = [compare(name) for name in names]
    print(f"{sum(agreeing)} of {len(agreeing)} cases agree")
    sys.exit(0 if all(agreeing) else 1)


if __name__ == "__main__":
    main()
