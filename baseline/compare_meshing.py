#!/usr/bin/env python3
"""Compares two OBJ meshes from `meshing`: sizes, surface area, and how far the vertices of each
are from the nearest vertex of the other. Upstream's meshes differ from run to run, so compare
several of them (or their spread) with the port's.

    python3 -B -I baseline/compare_meshing.py A.obj B.obj
"""
import math
import sys


def load(path):
    points, faces = [], []
    with open(path) as f:
        for line in f:
            if line.startswith("v "):
                points.append(tuple(float(x) for x in line.split()[1:4]))
            elif line.startswith("f "):
                faces.append(tuple(int(x.split("/")[0]) - 1 for x in line.split()[1:4]))
    return points, faces


def area(points, faces):
    total = 0.0
    for a, b, c in faces:
        pa, pb, pc = points[a], points[b], points[c]
        u = [pb[i] - pa[i] for i in range(3)]
        v = [pc[i] - pa[i] for i in range(3)]
        cross = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
        total += 0.5 * math.sqrt(sum(x * x for x in cross))
    return total


def nearest(points, others, cell):
    grid = {}
    for p in others:
        grid.setdefault(tuple(int(math.floor(x / cell)) for x in p), []).append(p)
    out = []
    for p in points:
        k = [int(math.floor(x / cell)) for x in p]
        best = float("inf")
        for r in (1, 2, 4, 8, 16):
            for dx in range(-r, r + 1):
                for dy in range(-r, r + 1):
                    for dz in range(-r, r + 1):
                        if max(abs(dx), abs(dy), abs(dz)) != r and r > 1:
                            continue
                        for q in grid.get((k[0] + dx, k[1] + dy, k[2] + dz), ()):
                            d = math.dist(p, q)
                            if d < best:
                                best = d
            if best <= r * cell:
                break
        out.append(best)
    return out


def quantiles(values):
    values = sorted(values)
    return [values[int(q * (len(values) - 1))] for q in (0.5, 0.9, 0.99, 1.0)]


def main(a, b):
    pa, fa = load(a)
    pb, fb = load(b)
    print(f"A: {len(pa)} vertices, {len(fa)} triangles, area {area(pa, fa):.4f}")
    print(f"B: {len(pb)} vertices, {len(fb)} triangles, area {area(pb, fb):.4f}")
    for name, lo, hi in (("x", 0, 0), ("y", 1, 1), ("z", 2, 2)):
        print(f"{name}: A [{min(p[lo] for p in pa):.3f}, {max(p[lo] for p in pa):.3f}]"
              f"  B [{min(p[lo] for p in pb):.3f}, {max(p[lo] for p in pb):.3f}]")
    cell = 0.01
    ab = nearest(pa, pb, cell)
    ba = nearest(pb, pa, cell)
    fmt = lambda q: " ".join(f"{x:.5f}" for x in q)
    print("A to B nearest vertex (median, 90 %, 99 %, max):", fmt(quantiles(ab)))
    print("B to A nearest vertex (median, 90 %, 99 %, max):", fmt(quantiles(ba)))


main(sys.argv[1], sys.argv[2])
