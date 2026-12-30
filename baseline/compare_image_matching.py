#!/usr/bin/env python3
"""Compares the port's imageMatching with the baseline's.

Both read the same scenes, made by upstream's cameraInit, so the pair files must be identical
and both must fail on the same command lines. Combined scenes are compared as JSON, with folders
resolved (upstream does not rebase them onto the output) and camera centres within 1e-12
(upstream recomputes them).

`--nbNeighbors 0` differs on purpose: upstream selects nothing, the port all neighbours.

The vocabulary tree methods differ on purpose too (see docs/agents/upstream-quirks.md), so their pairs
are checked against upstream's scores instead: upstream's `voctreeQueryUtility` prints how many
words each pair of images shares, and the port's pairs must be exactly the best of those. Its
features are extracted by the port, which `compare_features.py` holds to upstream's.

Usage: python3 -I baseline/compare_image_matching.py   (after `cargo build --release`)
"""
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INSTALL = ROOT / "tmp/baseline/install"
PORT = ROOT / "target/release/alicevision"
PHOTOS = ROOT / "tmp/datasets/monstree/full"
MINI = ROOT / "tmp/baseline/reference/mini3"
RECONSTRUCTION = MINI / "sfm.sfm"
WORK = ROOT / "tmp/compare_image_matching"
# Kept from run to run: extraction is the slow part.
FEATURES = ROOT / "tmp/compare_image_matching_features"
TREE = INSTALL / "share/aliceVision/vlfeat_K80L3.SIFT.tree"

ENV = dict(os.environ, ALICEVISION_ROOT=str(INSTALL))


def upstream(program, args):
    command = [str(INSTALL / f"bin/aliceVision_{program}")] + args
    return subprocess.run(command, env=ENV, capture_output=True)


def port(program, args):
    return subprocess.run([str(PORT), program] + args, capture_output=True)


def scenes():
    """All photos, every third of them, keyframes among them, and a few special cases."""
    full = WORK / "full.sfm"
    result = upstream(
        "cameraInit",
        ["--imageFolder", str(PHOTOS), "--output", str(full),
         "--sensorDatabase", str(INSTALL / "share/aliceVision/cameraSensors.db")],
    )
    result.check_returncode()
    data = json.loads(full.read_text())
    views = sorted(data["views"], key=lambda view: view["path"])

    def write(name, chosen):
        path = WORK / f"{name}.sfm"
        path.write_text(json.dumps(dict(data, views=chosen)))
        return str(path)

    # Frame numbers against the order of the file names, so that sorting by them shows.
    numbered = [dict(view, frameId=str(len(views) - i)) for i, view in enumerate(views)]
    return {
        "full": str(full),
        "third": write("third", views[::3]),
        "frames": write("frames", numbered),
        "keyframes": write("keyframes", numbered[::5]),
        "same-frame": write("same-frame", [dict(v, frameId="1") for v in views[:3]]),
        "no-frame": write("no-frame", [{k: v for k, v in view.items() if k != "frameId"}
                                       for view in views[:3]]),
        "one": write("one", views[:1]),
    }


def cases(s):
    full, third = ["-i", s["full"]], ["--inputB", s["third"]]
    sequential = full + ["--method", "Sequential"]
    window = ["-i", s["frames"], "--method", "KeyframesWindow", "--inputB", s["keyframes"]]
    yield "default", full
    yield "meshroom", full + [
        "--featuresFolders", str(WORK), "--method", "SequentialAndVocabularyTree",
        "--tree", "", "--weights", "", "--minNbImages", "200", "--maxDescriptors", "500",
        "--nbMatches", "40", "--nbNeighbors", "5", "--verboseLevel", "info"]
    yield "exhaustive", full + ["--method", "exhaustive"]
    for count in [0, 1, 2, 5, 100]:
        yield f"sequential {count}", sequential + ["--nbNeighbors", str(count)]
    # Upstream's Mirror wants features, which it does not use.
    yield "mirror", ["-i", str(MINI / "cameraInit.sfm"), "--method", "Mirror",
                     "-f", str(MINI / "features")]
    yield "frustum or tree, unposed", full + ["--method", "FrustumOrVocabularyTree"]
    yield "one view", ["-i", s["one"]]
    for mode in ["a/a+a/b", "a/ab", "a/b"]:
        for remove in ["True", "False"]:
            yield f"two scenes {mode}, remove {remove}", full + third + [
                "--matchingMode", mode, "--removeDuplicates", remove]
    yield "two scenes, sequential", full + third + [
        "--matchingMode", "a/b", "--method", "Sequential", "--nbNeighbors", "3"]
    for count in [1, 2, 20]:
        yield f"window {count}", window + ["--nbKeyframes", str(count)]

    yield "window of 0", window + ["--nbKeyframes", "0"]
    yield "window without keyframes", ["-i", s["frames"], "--method", "KeyframesWindow"]
    for name in ["same-frame", "no-frame"]:
        yield name, ["-i", s[name], "--method", "KeyframesWindow", "--inputB", s[name]]
    yield "keyframe not in scene", [
        "-i", s["third"], "--method", "KeyframesWindow", "--inputB", s["frames"]]
    yield "two scenes, mode a/a", full + third
    yield "one scene, mode a/b", full + ["--matchingMode", "a/b"]
    yield "two scenes, mirror", full + third + ["--method", "Mirror", "--matchingMode", "a/b",
                                                "-f", str(WORK)]
    yield "unknown method", full + ["--method", "all"]
    yield "tree needed, none given", full + ["--minNbImages", "0"]


def pairs_of(run, args, output):
    """The pair file written, or None if the program failed."""
    output.unlink(missing_ok=True)
    result = run("imageMatching", args + ["--output", str(output)])
    return output.read_bytes() if result.returncode == 0 else None


def difference(a, b, where=""):
    """The first place where two JSON values differ."""
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(set(a) | set(b)):
            if key not in a or key not in b:
                return f"{where}/{key} only in {'upstream' if key in a else 'the port'}"
            if found := difference(a[key], b[key], f"{where}/{key}"):
                return found
        return None
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return f"{where}: {len(a)} and {len(b)} entries"
        for i, (x, y) in enumerate(zip(a, b)):
            if found := difference(x, y, f"{where}[{i}]"):
                return found
        return None
    if a == b:
        return None
    try:
        # The two write numbers with different digits.
        tolerance = 1e-12 if "/center[" in where else 0
        if abs(float(a) - float(b)) <= tolerance:
            return None
    except (TypeError, ValueError):
        pass
    return f"{where}: {a!r} and {b!r}"


def combined(s):
    """The --outputCombinedSfM file of a new set of views added to a reconstruction."""
    for name, a, b in [
        ("combined, new views", s["third"], str(RECONSTRUCTION)),
        ("combined, the other way", str(RECONSTRUCTION), s["third"]),
    ]:
        outputs = []
        for who, run in [("upstream", upstream), ("port", port)]:
            scene = WORK / f"combined-{who}.sfm"
            scene.unlink(missing_ok=True)
            found = pairs_of(run, ["-i", a, "--inputB", b, "--matchingMode", "a/ab",
                                          "--outputCombinedSfM", str(scene)],
                             WORK / f"{who}.txt")
            assert found is not None, f"{who} failed on '{name}'"
            data = json.loads(scene.read_text())
            # Upstream leaves folders relative to the folder of B.
            base = Path(b).parent if who == "upstream" else WORK
            for key in ["featuresFolders", "matchesFolders"]:
                if key in data:
                    data[key] = [os.path.normpath(base / folder) for folder in data[key]]
            outputs.append((found, data))
        (pairs, scene), (port_pairs, port_scene) = outputs
        problem = "pairs differ" if pairs != port_pairs else difference(scene, port_scene)
        yield name, problem


def scores_of(scene, limit):
    """How many words each pair of views shares, as upstream counts them."""
    output, links = WORK / "scores.txt", WORK / "links"
    shutil.rmtree(links, ignore_errors=True)
    # Without --outdir the utility reads no scene, and without a query it fails.
    upstream("voctreeQueryUtility", [
        "-i", scene, "-q", scene, "-t", str(TREE), "-f", str(FEATURES), "-n", str(limit),
        "-r", "0", "--outdir", str(links), "-o", str(output)]).check_returncode()
    scores = {}
    for line in output.read_text().splitlines():
        if len(fields := line.split()) == 3:
            scores[int(fields[0]), int(fields[1])] = -int(float(fields[2]))
    return scores


def best(scores, view, others, count):
    """The `count` of `others` that share most words with `view`, itself aside; all for 0."""
    ranked = sorted((other for other in others if other != view),
                    key=lambda other: (-scores[view, other], other))
    return ranked[:count] if count else ranked


def expected_pairs(scores, a, b, mode, count):
    """The pairs the vocabulary tree should give for the views `a` and `b`."""
    databases = {"a/a": [a], "a/b": [b], "a/ab": [a | b], "a/a+a/b": [a, b]}[mode]
    return {(min(q, o), max(q, o)) if o in a else (q, o)
            for database in databases for q in a for o in best(scores, q, database, count)}


def read_pairs(data):
    pairs = set()
    for line in data.decode().splitlines():
        first, *others = map(int, line.split())
        pairs.update((first, other) for other in others)
    return pairs


def vocabulary_tree(s):
    """Yields each case and what is wrong with it, if anything."""
    if not list(FEATURES.glob("*.desc")):
        FEATURES.mkdir(parents=True, exist_ok=True)
        port("featureExtraction", ["--input", s["full"], "--describerTypes", "sift",
                                   "--output", str(FEATURES)]).check_returncode()
    views = lambda name: {int(v["viewId"]) for v in json.loads(Path(s[name]).read_text())["views"]}
    full, third = views("full"), views("third")
    common = ["--tree", str(TREE), "-f", str(FEATURES), "--minNbImages", "0"]
    one = ["-i", s["full"]]
    for limit in [500, 0]:
        scores = scores_of(s["full"], limit)
        with_limit = common + ["--maxDescriptors", str(limit)]
        for count in [0, 1, 2, 5, 40]:
            args = one + with_limit + ["--method", "VocabularyTree", "--nbMatches", str(count)]
            found = read_pairs(pairs_of(port, args, WORK / "port.txt"))
            expected = expected_pairs(scores, full, set(), "a/a", count)
            name = f"tree, {limit or 'all'} descriptors, {count or 'all'} matches"
            note = f"{len(found)} pairs"
            if count:
                theirs = read_pairs(pairs_of(upstream, args, WORK / "upstream.txt"))
                # Upstream counts the image itself, and its order among equals is its own.
                lowest = {q: sorted((scores[q, o] for o in full), reverse=True)[count - 1]
                          for q in full}
                stray = [p for p in theirs
                         if scores[p] < min(lowest[p[0]], lowest[p[1]])]
                note += f", upstream {len(theirs)}, {len(theirs & found)} in both"
                if stray:
                    yield name, f"upstream pairs outside its best by these scores: {stray[:3]}"
                    continue
            yield name, None if found == expected else (
                f"{len(found - expected)} pairs too many, {len(expected - found)} missing"), note

        args = one + with_limit + ["--method", "SequentialAndVocabularyTree",
                                   "--nbMatches", "5", "--nbNeighbors", "3"]
        found = read_pairs(pairs_of(port, args, WORK / "port.txt"))
        sequential = read_pairs(pairs_of(upstream, one + [
            "--method", "Sequential", "--nbNeighbors", "3"], WORK / "upstream.txt"))
        expected = sequential | expected_pairs(scores, full, set(), "a/a", 5)
        theirs = read_pairs(pairs_of(upstream, args, WORK / "upstream.txt"))
        yield (f"sequential and tree, {limit or 'all'} descriptors",
               None if found == expected else "other pairs",
               f"{len(found)} pairs; upstream keeps {len(theirs & sequential)} of "
               f"{len(sequential)} sequential ones")

    scores = scores_of(s["full"], 500)
    for mode in ["a/a+a/b", "a/ab", "a/b"]:
        for remove in [True, False]:
            a = full - third if remove else full
            args = one + common + ["--method", "VocabularyTree", "--nbMatches", "5",
                                   "--inputB", s["third"], "--matchingMode", mode,
                                   "--removeDuplicates", str(remove)]
            found = read_pairs(pairs_of(port, args, WORK / "port.txt"))
            expected = expected_pairs(scores, a, third, mode, 5)
            yield (f"tree, two scenes {mode}, remove {remove}",
                   None if found == expected else "other pairs", f"{len(found)} pairs")


def main():
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    s = scenes()
    failures = 0
    for name, args in cases(s):
        expected = pairs_of(upstream, args, WORK / "upstream.txt")
        found = pairs_of(port, args, WORK / "port.txt")
        if name == "sequential 0":
            every = pairs_of(port, ["-i", s["full"]], WORK / "port.txt")
            assert expected == b"" and found == every
            outcome = "differs as intended"
        elif expected == found:
            outcome = "both fail" if expected is None else f"same, {len(expected)} bytes"
        else:
            failures += 1
            describe = lambda x: "fails" if x is None else f"writes {len(x)} bytes"
            outcome = f"DIFFERENT: upstream {describe(expected)}, the port {describe(found)}"
        print(f"{name:40} {outcome}")
    for name, problem in combined(s):
        failures += problem is not None
        print(f"{name:40} {'same' if problem is None else 'DIFFERENT: ' + problem}")
    for name, problem, *note in vocabulary_tree(s):
        failures += problem is not None
        print(f"{name:40} {'as scored' if problem is None else 'DIFFERENT: ' + problem}"
              f"{'; ' + note[0] if note else ''}")
    print(f"{failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
