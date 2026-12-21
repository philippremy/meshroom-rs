#!/usr/bin/env python3
"""Compares the .sfm files of upstream's intrinsicsTransforming and the port's.

    python3 -I baseline/compare_intrinsics.py <upstream .sfm> <port .sfm>

Reports differences in structure and the largest numeric differences by kind of value.
Upstream writes six significant digits, so differences below 1e-5 (relative) are rounding.
"""
import json
import sys


def walk(a, b, path, out):
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(set(a) | set(b)):
            if key not in a or key not in b:
                out["structure"].append(f"{path}/{key}: only in {'port' if key in b else 'upstream'}")
            else:
                walk(a[key], b[key], f"{path}/{key}", out)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            out["structure"].append(f"{path}: {len(a)} against {len(b)} entries")
        for k, (x, y) in enumerate(zip(a, b)):
            walk(x, y, f"{path}[]", out)
    else:
        try:
            x, y = float(a), float(b)
        except (TypeError, ValueError):
            if a != b:
                out["text"].setdefault(path, set()).add((str(a)[:40], str(b)[:40]))
            return
        d = abs(x - y)
        if d > out["max"].get(path, (0, 0))[0]:
            out["max"][path] = (d, abs(x))


def key_by(entries, name):
    return {str(e.get(name)): e for e in entries}


def main():
    a = json.load(open(sys.argv[1]))
    b = json.load(open(sys.argv[2]))
    # Landmarks are compared by id, observations by view.
    for doc in (a, b):
        doc["landmarks"] = key_by(doc.get("structure", []), "landmarkId")
        for landmark in doc["landmarks"].values():
            landmark["observations"] = key_by(landmark.get("observations", []), "observationId")
        doc.pop("structure", None)
        doc["intrinsics"] = key_by(doc.get("intrinsics", []), "intrinsicId")
        doc["views"] = key_by(doc.get("views", []), "viewId")
    out = {"structure": [], "text": {}, "max": {}}
    walk(a, b, "", out)
    for line in out["structure"][:20]:
        print("structure:", line)
    print(f"{len(out['structure'])} structural differences")
    for path, values in sorted(out["text"].items()):
        print("text:", path, sorted(values)[:3])
    for path, (d, size) in sorted(out["max"].items(), key=lambda kv: -kv[1][0])[:12]:
        if d > 1e-12:
            print(f"max difference {d:.3g} at {path} (value about {size:.3g})")


main()
