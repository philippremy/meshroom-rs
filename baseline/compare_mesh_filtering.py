"""Compares two OBJ meshes point by point and triangle by triangle, the points as the single
precision floats they are (the writers print different numbers of digits).

python3 -I baseline/compare_mesh_filtering.py <upstream .obj> <port .obj>
"""
import struct
import sys


def single(x):
    return struct.unpack('f', struct.pack('f', x))[0]


def read(path):
    points, triangles = [], []
    with open(path) as f:
        for line in f:
            words = line.split()
            if not words:
                continue
            if words[0] == "v":
                points.append(tuple(single(float(w)) for w in words[1:4]))
            elif words[0] == "f":
                triangles.append(tuple(int(w.split("/")[0]) - 1 for w in words[1:4]))
    return points, triangles


a_points, a_triangles = read(sys.argv[1])
b_points, b_triangles = read(sys.argv[2])
print(f"points {len(a_points)} / {len(b_points)}, triangles {len(a_triangles)} / {len(b_triangles)}")
if len(a_points) == len(b_points):
    worst = 0.0
    differing = 0
    for p, q in zip(a_points, b_points):
        d = max(abs(x - y) for x, y in zip(p, q))
        worst = max(worst, d)
        differing += d > 0
    print(f"points that differ: {differing}, the worst by {worst:.3g}")
if len(a_triangles) == len(b_triangles):
    print("triangles equal:", a_triangles == b_triangles)
    print("triangles equal as sets of point triples:", sorted(map(sorted, a_triangles)) == sorted(map(sorted, b_triangles)))
