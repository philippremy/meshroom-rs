"""Compares the port's camera RAW reader (rawler) with LibRaw, which upstream uses through
OpenImageIO, set as upstream sets it: AHD, the camera's white balance, no brightening, linear
light with sRGB's primaries, not turned. Needs `rawpy` and `numpy`:

    uv venv tmp/rawler/venv && uv pip install --python tmp/rawler/venv/bin/python rawpy numpy
    cargo build --release -p av-image --example raw
    tmp/rawler/venv/bin/python -I baseline/compare_raw.py <path of the example> <file>...

Pixels are compared as sRGB, which is what features are extracted from, where the two images
overlap: they leave out different margins of the sensor.
"""

import os
import subprocess
import sys
import tempfile
import time

import numpy as np
import rawpy

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def libraw(path):
    with rawpy.imread(path) as raw:
        image = raw.postprocess(
            demosaic_algorithm=rawpy.DemosaicAlgorithm.AHD, use_camera_wb=True,
            output_color=rawpy.ColorSpace.sRGB, gamma=(1, 1), no_auto_bright=True,
            adjust_maximum_thr=0.0, highlight_mode=rawpy.HighlightMode.Clip,
            user_flip=0, output_bps=16)
    return image.astype(np.float32) / 65535


def srgb(v):
    return np.where(v <= 0.0031308, v * 12.92, 1.055 * np.maximum(v, 1e-9) ** (1 / 2.4) - 0.055)


def offset(a, b):
    """Where `a` starts in `b`, by phase correlation of their middles."""
    n = min(2048, *a.shape, *b.shape) // 2 * 2
    ya, xa = (a.shape[0] - n) // 2, (a.shape[1] - n) // 2
    yb, xb = (b.shape[0] - n) // 2, (b.shape[1] - n) // 2
    window = np.outer(np.hanning(n), np.hanning(n))
    fa, fb = (np.fft.rfft2((m - m.mean()) * window)
              for m in (a[ya:ya + n, xa:xa + n], b[yb:yb + n, xb:xb + n]))
    cross = fb * np.conj(fa)
    peak = np.fft.irfft2(cross / np.maximum(np.abs(cross), 1e-9), (n, n))
    y, x = np.unravel_index(peak.argmax(), peak.shape)
    y, x = (int(v) - n if v > n // 2 else int(v) for v in (y, x))
    return y + yb - ya, x + xb - xa


def main(example, files):
    os.makedirs(os.path.join(ROOT, "tmp"), exist_ok=True)
    with tempfile.TemporaryDirectory(dir=os.path.join(ROOT, "tmp")) as folder:
        output = subprocess.run([example, folder, *files], check=True, text=True,
                                stdout=subprocess.PIPE).stdout
        paths = {os.path.basename(f): f for f in files}
        for line in output.splitlines():
            name, *fields = line.split("\t")
            if fields[0] == "error":
                print(f"{name}: {fields[1]}\n")
                continue
            width, height = int(fields[0]), int(fields[1])
            ours = np.fromfile(os.path.join(folder, name + ".rgb"), "<f4").reshape(height, width, 3)
            started = time.time()
            theirs = libraw(paths[name])
            taken = time.time() - started
            y, x = offset(ours[..., 1], theirs[..., 1])
            y0, x0 = max(0, -y), max(0, -x)
            y1 = min(height, theirs.shape[0] - y)
            x1 = min(width, theirs.shape[1] - x)
            a, b = ours[y0:y1, x0:x1], theirs[y0 + y:y1 + y, x0 + x:x1 + x]
            middle = (b.min(axis=2) > 0.02) & (b.max(axis=2) < 0.9)
            ratio = [np.median(a[..., c][middle] / b[..., c][middle]) for c in range(3)]
            difference = np.abs(srgb(a) - srgb(b))
            print(f"{name}: {width}x{height}, LibRaw {theirs.shape[1]}x{theirs.shape[0]}, "
                  f"starting at {x},{y}")
            print(f"  colors over LibRaw's: {' '.join(f'{r:.4f}' for r in ratio)}")
            print(f"  sRGB difference: median {np.median(difference):.4f}, mean "
                  f"{difference.mean():.4f}, 99% {np.quantile(difference[::7, ::7], .99):.4f}")
            print(f"  {fields[3]} s, header {fields[2]} s; LibRaw {taken:.3f} s; "
                  f"preview {fields[4]}")
            print(f"  {fields[5]}\n")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
