#!/usr/bin/env python3
"""Compares two folders of filtered depth maps: depth, similarity and the number of consistent
views, per view, and the headers.

Usage: python3 -I baseline/compare_depth_filtering.py <port folder> <upstream folder>
"""
import sys
import zlib
import struct
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_depth_maps import compare_headers, read, share  # noqa: E402


def read_png(path):
    """The values of an 8-bit gray PNG."""
    data = path.read_bytes()
    at, idat = 8, b""
    while at < len(data):
        size, kind = struct.unpack_from(">I4s", data, at)
        body = data[at + 8:at + 8 + size]
        if kind == b"IHDR":
            width, height, depth, color = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and color == 0, (depth, color)
        elif kind == b"IDAT":
            idat += body
        at += 12 + size
    raw = zlib.decompress(idat)
    rows, stride, previous = [], width, bytearray(width)
    for y in range(height):
        start = y * (stride + 1)
        filter_type, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a = line[i - 1] if i else 0
            b = previous[i]
            c = previous[i - 1] if i else 0
            if filter_type == 1:
                line[i] = (line[i] + a) & 255
            elif filter_type == 2:
                line[i] = (line[i] + b) & 255
            elif filter_type == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif filter_type == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        rows.append(line)
        previous = line
    return [v for row in rows for v in row]


def main():
    ours, theirs = Path(sys.argv[1]), Path(sys.argv[2])
    headers = set()
    for path in sorted(theirs.glob("*_depthMap.exr")):
        view = path.name.split("_")[0]
        a_h, a = read(ours / path.name)
        b_h, b = read(path)
        same_depth = sum(x == y for x, y in zip(a, b))
        one = sum((x > 0) != (y > 0) for x, y in zip(a, b))
        _, sa = read(ours / f"{view}_simMap.exr")
        _, sb = read(theirs / f"{view}_simMap.exr")
        same_sim = sum(x == y for x, y in zip(sa, sb))
        na = read_png(ours / f"{view}_nmodMap.png")
        nb = read_png(theirs / f"{view}_nmodMap.png")
        same_nmod = sum(x == y for x, y in zip(na, nb))
        kept = sum(x > 0 for x in b)
        print(f"{view}: depth equal {share(same_depth, len(a))}, only one has one: {one} "
              f"(upstream keeps {kept}), sim equal {share(same_sim, len(sa))}, "
              f"consistent views equal {share(same_nmod, len(na))}")
        headers.update(compare_headers(a_h, b_h))
    print("headers:", "the same" if not headers else "")
    for line in sorted(headers):
        print("  " + line)


if __name__ == "__main__":
    main()
