#!/usr/bin/env python3
"""Compares every stage of making an HDR image with upstream's: the samples, the weights, the
camera responses of each method, the merged image, the light masks and the corrected highlights,
on made-up images.

Does not need the baseline, only upstream's sources in tmp/upstream/AliceVision and Eigen's
headers: those in tmp/eigen/eigen-3.4.0, or the folder that EIGEN names. What upstream's HDR library
takes from Boost, Ceres and OpenImageIO is written here; in Ceres's place, a few Gauss-Newton steps
on upstream's own cost function.

    cargo build --release -p av-hdr --example hdr_stages
    python3 -I baseline/compare_hdr.py
"""

import array
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
UPSTREAM = ROOT / "tmp" / "upstream" / "AliceVision" / "src"
EIGEN = pathlib.Path(os.environ.get("EIGEN", ROOT / "tmp" / "eigen" / "eigen-3.4.0"))
WORK = ROOT / "tmp" / "compare_hdr"
DRIVER = WORK / "hdr_stages"
PORT = ROOT / "tmp" / "target" / "release" / "examples" / "hdr_stages"

STUBS = {
    "boost/math/constants/constants.hpp": """#pragma once
namespace boost::math { template<class T> constexpr T pi() { return T(3.141592653589793238462643383279502884L); }
namespace constants { using boost::math::pi; } }
""",
    "OpenImageIO/imagebufalgo.h": "#pragma once\n",
    "dependencies/htmlDoc/htmlDoc.hpp": "#pragma once\n",
    "aliceVision/alicevision_omp.hpp": """#pragma once
inline int omp_get_max_threads() { return 1; }
inline int omp_get_thread_num() { return 0; }
""",
    "aliceVision/system/Logger.hpp": """#pragma once
#include <sstream>
#define ALICEVISION_LOG_TRACE(x)
#define ALICEVISION_LOG_DEBUG(x)
#define ALICEVISION_LOG_INFO(x)
#define ALICEVISION_LOG_WARNING(x)
#define ALICEVISION_LOG_ERROR(x)
""",
    "aliceVision/image/io.hpp": """#pragma once
#include <aliceVision/image/Image.hpp>
#include <string>
namespace aliceVision::image { struct ImageReadOptions {};
void readImage(const std::string&, Image<RGBfColor>&, const ImageReadOptions&); }
""",
    # Each parameter that moves has residuals of its own here, so they are solved one by one.
    "ceres/ceres.h": """#pragma once
#include <cmath>
#include <map>
#include <set>
#include <string>
#include <vector>
namespace ceres {
struct LossFunction {};
struct CostFunction { virtual ~CostFunction() = default;
virtual bool Evaluate(double const* const*, double*, double**) const = 0; };
template<int R, int... N> struct SizedCostFunction : CostFunction {};
struct Problem { struct Block { CostFunction* cost; double* moving; double* constant; };
std::vector<Block> blocks;
void AddParameterBlock(double*, int) {} void SetParameterBlockConstant(double*) {}
void AddResidualBlock(CostFunction* c, LossFunction*, double* a, double* b = nullptr) { blocks.push_back({c, a, b}); } };
enum { LEVENBERG_MARQUARDT, DENSE_NORMAL_CHOLESKY };
struct Solver { struct Options { int trust_region_strategy_type, linear_solver_type, max_num_iterations;
bool minimizer_progress_to_stdout, use_inner_iterations, use_nonmonotonic_steps; double function_tolerance, parameter_tolerance; };
struct Summary { std::string FullReport() { return {}; } }; };
inline void Solve(const Solver::Options&, Problem* problem, Solver::Summary*) {
for (int k = 0; k < 200; ++k) { std::map<double*, std::pair<double, double>> sums;
for (auto& b : problem->blocks) { double r[2], ja[2], jb[2]; double* j[] = {ja, jb}; double* p[] = {b.moving, b.constant};
b.cost->Evaluate(p, r, j); auto& s = sums[b.moving]; s.first += ja[0]*ja[0] + ja[1]*ja[1]; s.second += ja[0]*r[0] + ja[1]*r[1]; }
for (auto& [p, s] : sums) *p = std::fmax(-0.99, std::fmin(0.99, *p - 0.5 * s.second / s.first)); } }
}
""",
}

# What the port does otherwise, for upstream's is wrong (docs/upstream-quirks.md). GrossbergCalibrate:
# the conditions for a rising response weigh each direction with a first solution, where the weights
# are what is looked for. LaguerreBACalibration: the table ends one step early. convolution: the
# mirror at the right border is one pixel off.
FIXES = {
    "GrossbergCalibrate.cpp": ("(c(dim) * (fdim(eval_next, channel) - fdim(eval_cur, channel)))",
                               "((fdim(eval_next, channel) - fdim(eval_cur, channel)))"),
    "LaguerreBACalibration.cpp": ("1.0 / double(curve.size())", "1.0 / double(curve.size() - 1)"),
    "convolution.cpp": ("image.cols() - 2 - halfSigmaX", "image.cols() - 1 - halfSigmaX"),
}


def build_driver():
    stubs = WORK / "stubs"
    for name, text in STUBS.items():
        (stubs / name).parent.mkdir(parents=True, exist_ok=True)
        (stubs / name).write_text(text)
    hdr = UPSTREAM / "aliceVision" / "hdr"
    names = ["sampling", "hdrMerge", "rgbCurve", "DebevecCalibrate", "GrossbergCalibrate", "LaguerreBACalibration",
             "QuadProg++", "emorCurve", "emorCurveInv"]
    image = UPSTREAM / "aliceVision" / "image"
    sources = []
    for source in [ROOT / "baseline" / "hdr_stages.cpp", image / "filtering.cpp", image / "convolution.cpp",
                   *(hdr / f"{name}.cpp" for name in names)]:
        if source.name == "rgbCurve.cpp":
            # Without the chart, which needs upstream's HTML library.
            text = source.read_text()
            start, end = text.index("void rgbCurve::writeHtml"), text.index("void rgbCurve::read(")
            source = WORK / source.name
            source.write_text(text[:start] + text[end:])
        elif source.name in FIXES:
            before, after = FIXES[source.name]
            text = source.read_text()
            assert text.count(before) == 1
            source = WORK / source.name
            source.write_text(text.replace(before, after))
        sources.append(source)
    command = ["/usr/bin/clang++", "-std=c++20", "-O2", "-ffp-contract=off", "-w", "-DEIGEN_MAX_ALIGN_BYTES=0",
               "-DEIGEN_MAX_STATIC_ALIGN_BYTES=0", f"-I{stubs}", f"-I{UPSTREAM}",
               f"-iquote{hdr}", f"-iquote{image}", f"-I{EIGEN}"]
    objects, running = [], []
    for source in sources:
        objects.append(WORK / (source.stem + ".o"))
        running.append(subprocess.Popen([*command, "-c", str(source), "-o", str(objects[-1])]))
    if any([p.wait() for p in running]):
        sys.exit("upstream's side does not build")
    subprocess.run(["/usr/bin/clang++", *map(str, objects), "-o", str(DRIVER)], check=True)


def difference(a, b):
    """The largest difference of two files of floats, by the size of the values where above 1."""
    values = []
    for path in (a, b):
        values.append(array.array("f"))
        values[-1].frombytes(path.read_bytes())
    assert len(values[0]) == len(values[1]), a
    return max(abs(x - y) / max(1.0, abs(x)) if x == x and y == y else float("inf") for x, y in zip(*values))


# How far each kind of file may differ.
LIMITS = {"debevec.curve": 1e-6, "grossberg.curve": 1e-6, "laguerre.curve": 1e-6, ".curve": 0, ".image": 0}


def main():
    build_driver()
    failed = False
    scenes = (("three", (700, 500), ("0.0625", "0.25", "1")),
              ("five", (403, 607), ("0.001", "0.004", "0.0166", "0.0625", "0.25")))
    runs = []
    for name, size, exposures in scenes:
        folder = WORK / name
        for part in ("images", "upstream", "port"):
            (folder / part).mkdir(parents=True, exist_ok=True)
            for old in (folder / part).iterdir():
                old.unlink()
        numbers = [*map(str, size), *exposures]
        subprocess.run([PORT, "make", folder / "images", *numbers], check=True)
        runs += [subprocess.Popen([program, "run", folder / "images", folder / part, *numbers])
                 for program, part in ((DRIVER, "upstream"), (PORT, "port"))]
    if any([r.wait() for r in runs]):
        sys.exit("a side failed")
    for name, size, exposures in scenes:
        folder = WORK / name
        files = sorted(p.name for p in (folder / "upstream").iterdir())
        assert files == sorted(p.name for p in (folder / "port").iterdir())
        print(f"{name}: {size[0]}x{size[1]}, {len(exposures)} exposures")
        worst = {}
        for file in files:
            a, b = folder / "upstream" / file, folder / "port" / file
            if file.endswith(".dat"):
                same = a.read_bytes() == b.read_bytes()
                failed |= not same
                print(f"  {file:20}{'identical' if same else 'DIFFERENT'}, {a.stat().st_size} bytes")
                continue
            kind = file if file.endswith(".curve") else file.split("_")[2]
            worst[kind] = max(worst.get(kind, 0), difference(a, b))
        # The images have to show what most masks and the correction are for.
        for kind in ("low", "high"):
            assert any((folder / "port" / f"gaussian_0_{kind}.image").read_bytes()), kind
        for kind, value in worst.items():
            limit = next(v for k, v in LIMITS.items() if k in kind)
            failed |= value > limit
            print(f"  {kind:20}{value:.1e}{'' if value <= limit else '  TOO FAR'}")
    sys.exit(failed)


if __name__ == "__main__":
    main()
