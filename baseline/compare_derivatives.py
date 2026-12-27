#!/usr/bin/env python3
"""Compares the derivatives bundle adjustment uses, of every camera model with every distortion
and undistortion, with upstream's CostIntrinsicsProject, on random points.

Does not need the baseline, only upstream's sources in tmp/upstream/AliceVision and Eigen's
headers: those in tmp/eigen/eigen-3.4.0, or the folder that EIGEN names. The few things upstream's
camera classes take from Boost and Ceres are written here.

    cargo build --release -p av-sfm --example camera_derivatives
    python3 -I baseline/compare_derivatives.py
"""

import importlib.util
import os
import pathlib
import random
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
UPSTREAM = ROOT / "tmp" / "upstream" / "AliceVision" / "src"
EIGEN = pathlib.Path(os.environ.get("EIGEN", ROOT / "tmp" / "eigen" / "eigen-3.4.0"))
WORK = ROOT / "tmp" / "compare_derivatives"
DRIVER = WORK / "camera_derivatives"
PORT = ROOT / "tmp" / "target" / "release" / "examples" / "camera_derivatives"

STUBS = {
    "boost/math/constants/constants.hpp": """#pragma once
namespace boost::math { template<class T> constexpr T pi() { return T(3.141592653589793238462643383279502884L); }
namespace constants { using boost::math::pi; } }
""",
    "boost/algorithm/string.hpp": """#pragma once
#include <algorithm>
#include <cctype>
#include <string>
namespace boost { inline std::string to_lower_copy(std::string s)
{ std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return std::tolower(c); }); return s; }
inline void to_lower(std::string& s) { s = to_lower_copy(s); } }
""",
    "boost/detail/bitmask.hpp": "#pragma once\n#define BOOST_BITMASK(T)\n",
    "ceres/ceres.h": """#pragma once
#include <cstdint>
#include <vector>
namespace ceres { class CostFunction { public: virtual ~CostFunction() = default;
virtual bool Evaluate(double const* const*, double*, double**) const = 0;
protected: void set_num_residuals(int) {} std::vector<std::int32_t>* mutable_parameter_block_sizes() { return &_sizes; }
private: std::vector<std::int32_t> _sizes; }; }
""",
    "aliceVision/stl/FlatMap.hpp": """#pragma once
#include <map>
namespace aliceVision::stl { template<class K, class V> using flat_map = std::map<K, V>; }
""",
    # Resampling images, which is not used here.
    "aliceVision/camera/cameraUndistortImage.hpp": "#pragma once\n",
    "aliceVision/sfmData/SfMData.hpp": "#pragma once\n#include <aliceVision/sfmData/Observation.hpp>\n#include <aliceVision/camera/camera.hpp>\n",
}


def build_driver():
    stubs = WORK / "stubs"
    for name, text in STUBS.items():
        (stubs / name).parent.mkdir(parents=True, exist_ok=True)
        (stubs / name).write_text(text)
    sources = [ROOT / "baseline" / "camera_derivatives.cpp"]
    sources += [p for p in (UPSTREAM / "aliceVision" / "camera").glob("*.cpp") if not p.name.endswith("_test.cpp")]
    sources += [UPSTREAM / "aliceVision" / "numeric" / n for n in ("numeric.cpp", "projection.cpp")]
    sources += [UPSTREAM / "aliceVision" / "geometry" / "Pose3.cpp"]
    command = ["/usr/bin/clang++", "-std=c++20", "-O1", "-ffp-contract=off", "-w", "-DEIGEN_MAX_ALIGN_BYTES=0",
               "-DEIGEN_MAX_STATIC_ALIGN_BYTES=0", f"-I{stubs}", f"-I{UPSTREAM}", f"-I{EIGEN}"]
    objects = []
    running = []
    for source in filter(pathlib.Path.exists, sources):
        objects.append(WORK / (source.stem + ".o"))
        running.append(subprocess.Popen([*command, "-c", str(source), "-o", str(objects[-1])]))
    if any([p.wait() for p in running]):
        sys.exit("upstream's side does not build")
    subprocess.run(["/usr/bin/clang++", *map(str, objects), "-o", str(DRIVER)], check=True)


def main():
    spec = importlib.util.spec_from_file_location("compare_projection", ROOT / "baseline" / "compare_projection.py")
    projection = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(projection)
    build_driver()
    generator = random.Random(1)
    agreeing = total = 0
    print(f"{'camera':45}{'residual':>10}{'jacobian':>10}")
    for camera in projection.cameras():
        # Upstream's equidistant and 360 degree derivatives divide by zero on the axis, which is
        # the first point.
        lines = [f"{line} {generator.uniform(0.5, 8)!r}" for line in projection.cases(*camera, generator)][1:]
        upstream, port = projection.run(DRIVER, lines), projection.run(PORT, lines)
        assert len(upstream) == len(port) == len(lines) and len(upstream[0]) == len(port[0])
        residual = max(projection.worst(a[:2], b[:2]) for a, b in zip(upstream, port))
        jacobian = max(projection.worst(a[2:], b[2:]) for a, b in zip(upstream, port))
        total += 1
        agreeing += residual < 1e-9 and jacobian < 1e-9
        print(f"{' '.join(camera):45}{residual:10.1e}{jacobian:10.1e}")
    print(f"{agreeing} of {total} cameras agree")
    sys.exit(0 if agreeing == total else 1)


if __name__ == "__main__":
    main()
