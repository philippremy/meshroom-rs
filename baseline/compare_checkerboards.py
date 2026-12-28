#!/usr/bin/env python3
"""Compares the corners checkerboardDetection finds with those upstream's detector finds, and both
with where they are, on made-up pictures of a board through a lens that distorts.

Does not need the baseline, only upstream's sources in tmp/upstream/AliceVision, with the tag of the
release 3.4.0, and Eigen's headers: those in tmp/eigen/eigen-3.4.0, or the folder that EIGEN names.
OpenImageIO, which only makes the pictures smaller here, has a stand-in.

Upstream misses the board that is turned by about 45 degrees, and its corners are up to 0.7 pixels
off (docs/upstream-quirks.md). Otherwise both must find the same ones.

    cargo build --release -p alicevision
    python3 -I baseline/compare_checkerboards.py
"""

import json
import math
import os
import pathlib
import struct
import subprocess
import sys
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
UPSTREAM = ROOT / "tmp" / "upstream" / "AliceVision"
RELEASE = "v3.4.0"
EIGEN = pathlib.Path(os.environ.get("EIGEN", ROOT / "tmp" / "eigen" / "eigen-3.4.0"))
WORK = ROOT / "tmp" / "compare_checkerboards"
DRIVER = WORK / "detect"
PORT = ROOT / "tmp" / "target" / "release" / "aliceVision_checkerboardDetection"
SIZE = (1600, 1200)
# In pixels: how far the port's corners may be off, and how far from upstream's.
OWN_LIMIT = 0.35
LIMIT = 0.8
MISSED = {"turned"}

STUBS = {
    "boost/math/constants/constants.hpp": """#pragma once
namespace boost::math::constants { template<class T> constexpr T pi() { return T(3.141592653589793238462643383279502884L); } }
""",
    "aliceVision/config.hpp": "#pragma once\n",
    "aliceVision/system/Logger.hpp": """#pragma once
#define ALICEVISION_LOG_INFO(a)
#define ALICEVISION_LOG_DEBUG(a)
""",
    "aliceVision/image/imageAlgo.hpp": """#pragma once
#include <aliceVision/image/Image.hpp>
#include <stdexcept>
namespace aliceVision::imageAlgo {
inline void resizeImage(int, int, const image::Image<image::RGBColor>&, image::Image<image::RGBColor>&)
{ throw std::runtime_error("only square pixels here"); }
}
""",
    # Lanczos with three lobes, edges repeated.
    "OpenImageIO/imagebufalgo.h": """#pragma once
#include <algorithm>
#include <cmath>
#include <vector>
namespace OIIO {
struct TypeDesc { enum Kind { FLOAT }; };
struct ImageSpec { int w, h; ImageSpec(int w, int h, int, TypeDesc::Kind) : w(w), h(h) {} };
struct ImageBuf { ImageSpec s; float* d; ImageBuf(const ImageSpec& s, float* d) : s(s), d(d) {} };
namespace ImageBufAlgo {
inline double lanczos(double x) {
  x = std::abs(x);
  if (x >= 3) return 0;
  if (x < 1e-9) return 1;
  const double p = M_PI * x;
  return 3 * std::sin(p) * std::sin(p / 3) / (p * p);
}
struct Taps {
  int count; std::vector<int> first; std::vector<double> weights;
  Taps(int from, int to) {
    const double ratio = double(to) / from; const int radius = int(std::ceil(3 / ratio)); count = 2 * radius + 1;
    for (int x = 0; x < to; ++x) {
      const double at = (x + .5) / ratio; const int floor = int(at); first.push_back(floor - radius);
      double sum = 0; const size_t begin = weights.size();
      for (int k = 0; k < count; ++k) { weights.push_back(lanczos(ratio * (k - radius - (at - floor - .5)))); sum += weights.back(); }
      for (size_t k = begin; k < weights.size(); ++k) weights[k] /= sum;
    }
  }
};
inline bool resize(ImageBuf& out, const ImageBuf& in) {
  const Taps columns(in.s.w, out.s.w), rows(in.s.h, out.s.h);
  std::vector<double> half(size_t(out.s.w) * in.s.h);
  for (int y = 0; y < in.s.h; ++y) for (int x = 0; x < out.s.w; ++x) for (int k = 0; k < columns.count; ++k)
    half[size_t(y) * out.s.w + x] += columns.weights[size_t(x) * columns.count + k] * in.d[size_t(y) * in.s.w + std::clamp(columns.first[x] + k, 0, in.s.w - 1)];
  for (int y = 0; y < out.s.h; ++y) for (int x = 0; x < out.s.w; ++x) {
    double sum = 0;
    for (int k = 0; k < rows.count; ++k) sum += rows.weights[size_t(y) * rows.count + k] * half[size_t(std::clamp(rows.first[y] + k, 0, in.s.h - 1)) * out.s.w + x];
    out.d[size_t(y) * out.s.w + x] = float(sum);
  }
  return true;
}
} }
""",
}

MAIN = """
#include <aliceVision/calibration/checkerDetector.hpp>
#include <Eigen/Geometry>
#include <cstdio>
#include <fstream>
#include <random>
using namespace aliceVision;
using Eigen::Matrix3d; using Eigen::Vector2d; using Eigen::Vector3d;

struct Case { const char* name; Vector3d turn, position; double k1, k2, blur, noise, contrast; };
const int W = 1600, H = 1200, COLUMNS = 16, ROWS = 12;
const Vector2d MIDDLE(W / 2.0, H / 2.0);

Vector2d undistort(const Vector2d& p, const Case& c) {
  const Vector2d n = (p - MIDDLE) / MIDDLE.norm(); const double r = n.squaredNorm();
  return n * (1 + c.k1 * r + c.k2 * r * r) * MIDDLE.norm() + MIDDLE;
}

int main(int, char** argv) {
  const double degree = M_PI / 180;
  const Case cases[] = {
    {"flat", {0, 0, 0}, {0, 0, 12}, .12, .03, 0, 0, 1},
    {"tilted", {25, -20, 8}, {.3, -.2, 13}, .12, .03, 1, 2, 1},
    {"turned", {-15, 20, 47}, {0, 0, 14}, -.1, .02, 1.5, 4, .5},
    {"close", {10, 30, -12}, {0, 0, 8}, .15, 0, 2.5, 3, .7},
    {"dim", {-30, 5, 95}, {.5, .3, 13}, -.08, 0, 1, 6, .25},
  };
  std::mt19937 random(1);
  for (const Case& c : cases) {
    Matrix3d plane = (Eigen::AngleAxisd(c.turn.z() * degree, Vector3d::UnitZ()) * Eigen::AngleAxisd(c.turn.y() * degree, Vector3d::UnitY()) * Eigen::AngleAxisd(c.turn.x() * degree, Vector3d::UnitX())).toRotationMatrix();
    plane.col(2) = c.position;
    Matrix3d K; K << 1500, 0, MIDDLE.x(), 0, 1500, MIDDLE.y(), 0, 0, 1;
    const Matrix3d onImage = K * plane, onBoard = onImage.inverse();
    std::vector<double> values(size_t(W) * H);
    const int samples = 6;
    for (int y = 0; y < H; ++y) for (int x = 0; x < W; ++x) {
      double sum = 0;
      for (int s = 0; s < samples * samples; ++s) {
        const Vector2d p = undistort({x + (s % samples + .5) / samples, y + (s / samples + .5) / samples}, c);
        const Vector2d b = (onBoard * p.homogeneous()).hnormalized() + Vector2d(COLUMNS, ROWS) / 2;
        const bool inside = b.x() >= 0 && b.y() >= 0 && b.x() < COLUMNS && b.y() < ROWS;
        sum += !inside || (int(b.x()) + int(b.y())) % 2;
      }
      values[size_t(y) * W + x] = sum / (samples * samples) * 200 * c.contrast + 30;
    }
    if (c.blur > 0) {
      const int radius = int(std::ceil(4 * c.blur)); std::vector<double> kernel; double total = 0;
      for (int i = -radius; i <= radius; ++i) { kernel.push_back(std::exp(-i * i / (2 * c.blur * c.blur))); total += kernel.back(); }
      for (bool across : {true, false}) {
        const std::vector<double> before = values;
        for (int y = 0; y < H; ++y) for (int x = 0; x < W; ++x) {
          double sum = 0;
          for (int i = -radius; i <= radius; ++i) sum += kernel[i + radius] * (across ? before[size_t(y) * W + std::clamp(x + i, 0, W - 1)] : before[size_t(std::clamp(y + i, 0, H - 1)) * W + x]);
          values[size_t(y) * W + x] = sum / total;
        }
      }
    }
    std::normal_distribution<double> noise(0, std::max(c.noise, 1e-9));
    image::Image<image::RGBColor> picture(W, H);
    for (int y = 0; y < H; ++y) for (int x = 0; x < W; ++x)
      picture(y, x) = image::RGBColor((unsigned char)std::lround(std::clamp(values[size_t(y) * W + x] + noise(random), 0.0, 255.0)));
    const std::string base = std::string(argv[1]) + "/" + c.name;
    std::ofstream(base + ".rgb", std::ios::binary).write((const char*)picture.data(), size_t(W) * H * 3);

    std::ofstream truth(base + ".truth");
    for (int row = 1; row < ROWS; ++row) for (int column = 1; column < COLUMNS; ++column) {
      const Vector2d ideal = (onImage * Vector3d(column - COLUMNS / 2.0, row - ROWS / 2.0, 1)).hnormalized();
      if ((ideal - MIDDLE).norm() > 1.3 * MIDDLE.norm()) continue;
      Vector2d p = ideal;
      for (int i = 0; i < 200; ++i) p -= undistort(p, c) - ideal;
      if (p.x() > 6 && p.y() > 6 && p.x() < W - 6 && p.y() < H - 6) truth << p.transpose() << "\\n";
    }
    calibration::CheckerDetector detector;
    detector.process(picture, 2, 5, 7, false, true, false);
    std::ofstream found(base + ".upstream");
    const auto corners = detector.getCorners();
    for (const auto& board : detector.getBoards()) for (int i = 0; i < board.rows(); ++i) for (int j = 0; j < board.cols(); ++j)
      if (board(i, j) != UndefinedIndexT) found << corners[board(i, j)].center.transpose() << "\\n";
    std::printf("%s\\n", c.name);
  }
}
"""


def git(*arguments):
    return subprocess.run(["git", "-C", UPSTREAM, *arguments], check=True, capture_output=True, text=True).stdout


def build():
    source = WORK / "src"
    names = git("ls-tree", "-r", "--name-only", RELEASE, "--", "src/aliceVision/image", "src/aliceVision/numeric",
                "src/aliceVision/types.hpp").split()
    names = [n for n in names if n.endswith(".hpp")] + ["src/aliceVision/image/convolution.cpp"]
    names += [f"src/aliceVision/calibration/checkerDetector.{end}" for end in ("cpp", "hpp")]
    files = {name[4:]: git("show", f"{RELEASE}:{name}") for name in names} | STUBS | {"main.cpp": MAIN}
    for name, text in files.items():
        (source / name).parent.mkdir(parents=True, exist_ok=True)
        (source / name).write_text(text)
    includes = [f"-I{source}", f"-I{EIGEN}", *(f for name in ("map", "set", "unordered_set") for f in ("-include", name))]
    command = ["c++", "-std=c++20", "-O2", "-w", "-DEIGEN_MAX_ALIGN_BYTES=0", "-DEIGEN_MAX_STATIC_ALIGN_BYTES=0", *includes,
               source / "main.cpp", source / "aliceVision/calibration/checkerDetector.cpp",
               source / "aliceVision/image/convolution.cpp", "-o", DRIVER]
    subprocess.run(command, check=True)


def write_png(path, pixels):
    width, height = SIZE

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\0" + pixels[y * width * 3:(y + 1) * width * 3] for y in range(height))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b""))


def run_port(names):
    views = [{"viewId": str(i + 1), "poseId": str(i + 1), "path": str(WORK / f"{name}.png"),
              "width": str(SIZE[0]), "height": str(SIZE[1]), "metadata": {}} for i, name in enumerate(names)]
    scene = WORK / "scene.sfm"
    scene.write_text(json.dumps({"version": ["1", "2", "12"], "views": views}))
    subprocess.run([PORT, "-i", scene, "-o", WORK / "found", "-v", "error"], check=True)
    found = {}
    for i, name in enumerate(names):
        data = json.loads((WORK / "found" / f"checkers_{i + 1}.json").read_text())
        corners = [(c["center_x"], c["center_y"]) for c in data["corners"]]
        found[name] = [corners[c] for board in data["boards"] for c in board["data"] if c != 2**32 - 1]
    return found


def read(name):
    return [tuple(map(float, line.split())) for line in (WORK / name).read_text().splitlines()]


def distances(points, others):
    return [min((math.dist(p, q) for q in others), default=math.inf) for p in points]


def describe(errors):
    if not errors:
        return "nothing"
    mean = math.sqrt(sum(e * e for e in errors) / len(errors))
    return f"{len(errors)} corners, {mean:.3f} pixels off (at most {max(errors):.3f})"


def main():
    WORK.mkdir(parents=True, exist_ok=True)
    build()
    names = subprocess.run([DRIVER, WORK], check=True, capture_output=True, text=True).stdout.split()
    for name in names:
        write_png(WORK / f"{name}.png", (WORK / f"{name}.rgb").read_bytes())
    found = run_port(names)
    failed = False
    for name in names:
        truth, upstream, port = read(f"{name}.truth"), read(f"{name}.upstream"), found[name]
        errors = distances(port, truth)
        same = max(distances(port, upstream) + distances(upstream, port), default=0.0) < LIMIT
        good = max(errors, default=math.inf) < OWN_LIMIT and len(port) >= 0.95 * len(truth)
        good = good and (not upstream if name in MISSED else same)
        failed |= not good
        print(f"{name}: {len(truth)} corners in the picture\n  upstream {describe(distances(upstream, truth))}\n"
              f"  port     {describe(errors)}{'' if good else '  WRONG'}")
    sys.exit(failed)


if __name__ == "__main__":
    main()
