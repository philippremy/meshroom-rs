"""Compares the filters of `imageProcessing` with OpenImageIO's and OpenCV's own, on made-up
images. Needs Python with numpy, OpenImageIO and opencv-python-headless (from PyPI; tried with
3.2.3 and 5.1.0): python3 -I baseline/compare_filters.py"""

import pathlib
import subprocess
import sys

import cv2
import numpy as np
import OpenImageIO as oiio
from OpenImageIO import ImageBufAlgo as algo

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORK = ROOT / "tmp/compare-filters"
W, H = 150, 110


def buffer(pixels):
    pixels = np.ascontiguousarray(pixels, np.float32)
    made = oiio.ImageBuf(oiio.ImageSpec(pixels.shape[1], pixels.shape[0], pixels.shape[2], "float"))
    made.set_pixels(oiio.ROI(), pixels)
    return made


def pixels_of(made):
    return made.get_pixels("float")


def inputs():
    random = np.random.default_rng(3)
    y, x = np.mgrid[0:H, 0:W]
    photo = np.stack([x / W, y / H, (np.sin(x / 9) + np.cos(y / 7)) / 4 + 0.5, 1.0 * (x >= 0)], -1)
    photo[..., :3] += random.normal(0, 0.06, (H, W, 3))
    photo[30:60, 40:90, :3] = photo[30:60, 40:90, :3] * 0.3 + 0.6
    photo[..., 3] = random.uniform(0.2, 1, (H, W))
    photo = photo.astype(np.float32)
    broken = photo.copy()
    broken[random.random((H, W)) < 0.05] = np.nan
    broken[10:14, 10:14, 1] = np.inf
    holes = photo.copy()
    holes[..., 3] = 1
    holes[random.random((H, W)) < 0.1] = 0
    holes[50:80, 20:50] = 0
    holes[90:92, :, 3] = 0.5
    return photo, broken, holes


def references(photo, broken, holes):
    def colors(changed):
        out = photo.copy()
        out[..., :3] = changed
        return out

    found = {"nonfinite": pixels_of(algo.fixNonFinite(buffer(broken), oiio.NONFINITE_BOX3, nthreads=1))}
    holes = holes.copy()
    holes[..., :3] *= holes[..., 3:]
    found["fill"] = pixels_of(algo.fillholes_pushpull(buffer(holes)))
    rgb = buffer(photo[..., :3])
    found["contrast"] = colors(pixels_of(algo.contrast_remap(rgb, 0.0, 1.0, 0.0, 1.0, 3.5, 0.5)))
    for side in (3, 4, 5):
        found[f"median{side}"] = pixels_of(algo.median_filter(buffer(photo), side, side))
    for width in (1, 3, 5, 9):
        found[f"sharpen{width}"] = pixels_of(algo.unsharp_mask(buffer(photo), "gaussian", float(width), 1.7, 0.05))
    for kind, a, b, mono in (("uniform", -0.1, 0.3, False), ("gaussian", 0.1, 0.2, True), ("salt", 0.7, 0.2, True)):
        noisy = buffer(photo[..., :3])
        algo.noise(noisy, kind, a, b, mono, 0)
        found[kind] = colors(pixels_of(noisy))

    bgr = np.ascontiguousarray(photo[..., 2::-1])
    found["bilateral0"] = colors(cv2.bilateralFilter(bgr, 0, sigmaColor=0.3, sigmaSpace=2.5)[..., ::-1])
    found["bilateral7"] = colors(cv2.bilateralFilter(bgr, 7, sigmaColor=0.1, sigmaSpace=4.0)[..., ::-1])
    for name, limit, grid in (("clahe4", 4.0, 8), ("clahe0", 0.0, 7)):
        lab = cv2.cvtColor(bgr, cv2.COLOR_LBGR2Lab)
        light = np.rint(lab[..., 0] / np.float32(100) * np.float32(65535)).astype(np.uint16)
        light = cv2.createCLAHE(limit, (grid, grid)).apply(light)
        lab[..., 0] = light.astype(np.float32) / 65535 * 100
        found[name] = colors(cv2.cvtColor(lab, cv2.COLOR_Lab2LBGR)[..., ::-1])
    lab = cv2.cvtColor(np.clip(np.trunc(bgr * np.float32(255)), 0, 255).astype(np.uint8), cv2.COLOR_LBGR2Lab)
    for name, strength, color, template, search in (("nlm7", 5.0, 10.0, 7, 21), ("nlm5", 20.0, 3.0, 5, 11)):
        light = cv2.fastNlMeansDenoising(lab[..., :1].copy(), None, strength, template, search)
        rest = cv2.fastNlMeansDenoising(lab[..., 1:].copy(), None, color, template, search)
        bytes_ = cv2.cvtColor(np.dstack([light.reshape(H, W), rest]), cv2.COLOR_Lab2LBGR)
        found[name] = colors(bytes_[..., ::-1].astype(np.float32) / 255)
    for orientation in range(1, 9):
        turned = buffer(photo)
        turned.specmod().attribute("Orientation", orientation)
        found[f"orientation{orientation}"] = pixels_of(algo.reorient(turned))
    return found


def main():
    WORK.mkdir(parents=True, exist_ok=True)
    made = inputs()
    for name, pixels in zip(("photo", "broken", "holes"), made):
        pixels.tofile(WORK / f"{name}.in")
    subprocess.run(["cargo", "run", "--release", "-q", "-p", "av-image", "--example", "filters", "--",
                    str(WORK), str(W), str(H)], cwd=ROOT, check=True)
    failed = False
    for name, expected in references(*made).items():
        ours = np.fromfile(WORK / f"{name}.out", np.float32).reshape(expected.shape)
        off = np.abs(ours - expected)
        part = np.mean(off > 1e-5)
        # A rounding can decide whether a difference reaches the sharpening's threshold, or which
        # step of a coarse histogram a pixel is at.
        good = np.isfinite(off).all() and part < (0.02 if name.startswith("clahe") else 1e-4)
        failed |= not good
        print(f"{'ok ' if good else 'BAD'} {name:12} at most {off.max():.2g} off, {100 * part:.3f} % by more than 1e-5")
    sys.exit(failed)


main()
