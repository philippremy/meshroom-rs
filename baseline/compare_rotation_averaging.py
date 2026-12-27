#!/usr/bin/env python3
"""Compares the rotations of cameras found from those between them (panoramaEstimation's
L2_minimization) with upstream's, on made-up cameras with noise and some wrong relations.

Does not need the baseline, only upstream's sources in tmp/upstream/AliceVision and Eigen's
headers: those in tmp/eigen/eigen-3.4.0, or the folder that EIGEN names. In Ceres's place there are
Gauss-Newton steps, on upstream's own cost function and Ceres's robust loss, until nothing moves; so
does the port here, though its programs stop where Ceres does, up to 0.002 radians from there.

    cargo build --release -p av-sfm --example rotation_averaging
    python3 -I baseline/compare_rotation_averaging.py
"""

import math
import os
import pathlib
import random
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
UPSTREAM = ROOT / "tmp" / "upstream" / "AliceVision" / "src"
EIGEN = pathlib.Path(os.environ.get("EIGEN", ROOT / "tmp" / "eigen" / "eigen-3.4.0"))
WORK = ROOT / "tmp" / "compare_rotation_averaging"
DRIVER = WORK / "rotation_averaging"
PORT = ROOT / "tmp" / "target" / "release" / "examples" / "rotation_averaging"
# In radians.
LIMIT = 1e-6

STUBS = {
    "boost/math/constants/constants.hpp": """#pragma once
namespace boost::math { template<class T> constexpr T pi() { return T(3.141592653589793238462643383279502884L); }
namespace constants { using boost::math::pi; } }
""",
    "aliceVision/config.hpp": "#pragma once\n#define ALICEVISION_IS_DEFINED(x) x\n#define ALICEVISION_HAVE_OPENMP 0\n",
    "aliceVision/system/Logger.hpp": "#pragma once\n#define ALICEVISION_LOG_DEBUG(x)\n",
    "ceres/rotation.h": "#pragma once\n",
    "ceres/ceres.h": """#pragma once
#include <Eigen/Dense>
#include <Eigen/Geometry>
#include <functional>
#include <map>
#include <memory>
#include <vector>
#define CERES_VERSION_MAJOR 2
namespace ceres {
inline void AngleAxisToRotationMatrix(const double* a, double* r) {
Eigen::Map<const Eigen::Vector3d> v(a); Eigen::Map<Eigen::Matrix3d> m(r); const double n = v.norm();
if (n < 1e-300) m.setIdentity(); else m = Eigen::AngleAxisd(n, v / n).toRotationMatrix(); }
inline void RotationMatrixToAngleAxis(const double* r, double* a) {
Eigen::Quaterniond q(Eigen::Map<const Eigen::Matrix3d>(r).eval()); if (q.w() < 0) q.coeffs() *= -1;
const double s = q.vec().norm(); Eigen::Map<Eigen::Vector3d> v(a);
if (s < 1e-300) v.setZero(); else v = q.vec() * (2 * std::atan2(s, q.w()) / s); }
struct CostFunction { std::function<void(const double*, const double*, double*)> error; };
template<class F, int, int, int> struct AutoDiffCostFunction : CostFunction {
AutoDiffCostFunction(F* f) { error = [f](const double* a, const double* b, double* r) { (*f)(a, b, r); }; } };
struct LossFunction { double width; };
struct SoftLOneLoss : LossFunction { SoftLOneLoss(double a) : LossFunction{a} {} };
struct Problem { struct Block { CostFunction* cost; LossFunction* loss; double *a, *b; }; std::vector<Block> blocks;
void AddResidualBlock(CostFunction* c, LossFunction* l, double* a, double* b) { blocks.push_back({c, l, a, b}); } };
enum { SUITE_SPARSE, EIGEN_SPARSE, SPARSE_NORMAL_CHOLESKY, DENSE_NORMAL_CHOLESKY };
inline bool IsSparseLinearAlgebraLibraryTypeAvailable(int) { return true; }
struct Solver { struct Options { int linear_solver_type, num_threads, max_num_consecutive_invalid_steps; };
struct Summary { bool IsSolutionUsable() { return true; } }; };
inline void Solve(const Solver::Options&, Problem* problem, Solver::Summary*) {
std::map<double*, int> places;
for (auto& b : problem->blocks) for (double* p : {b.a, b.b}) places.emplace(p, 0);
int n = 0; for (auto& p : places) p.second = 3 * n++;
for (int step = 0; step < 300; ++step) {
Eigen::MatrixXd H = Eigen::MatrixXd::Identity(3 * n, 3 * n) * 1e-9; Eigen::VectorXd g = Eigen::VectorXd::Zero(3 * n);
for (auto& b : problem->blocks) { Eigen::Vector3d r, up, down; b.cost->error(b.a, b.b, r.data());
Eigen::Matrix<double, 3, 6> J; for (int k = 0; k < 6; ++k) { double* p = k < 3 ? b.a + k : b.b + k - 3; const double was = *p;
*p = was + 1e-6; b.cost->error(b.a, b.b, up.data()); *p = was - 1e-6; b.cost->error(b.a, b.b, down.data()); *p = was;
J.col(k) = (up - down) / 2e-6; }
const double w = 1 / std::sqrt(1 + r.squaredNorm() / (b.loss->width * b.loss->width));
const int at[] = {places[b.a], places[b.b]};
for (int k = 0; k < 2; ++k) { g.segment<3>(at[k]) += w * J.middleCols<3>(3 * k).transpose() * r;
for (int l = 0; l < 2; ++l) H.block<3, 3>(at[k], at[l]) += w * J.middleCols<3>(3 * k).transpose() * J.middleCols<3>(3 * l); } }
const Eigen::VectorXd d = H.ldlt().solve(g);
for (auto& p : places) for (int k = 0; k < 3; ++k) p.first[k] -= d[p.second + k];
if (d.norm() < 1e-13) break; } }
}
""",
}


def times(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


def transposed(a):
    return [list(row) for row in zip(*a)]


def turn(axis, angle):
    length = math.sqrt(sum(v * v for v in axis))
    x, y, z = (v / length for v in axis)
    c, s = math.cos(angle), math.sin(angle)
    t = 1 - c
    return [[t * x * x + c, t * x * y - s * z, t * x * z + s * y],
            [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
            [t * x * z - s * y, t * y * z + s * x, t * z * z + c]]


def anywhere():
    return [random.gauss(0, 1) for _ in range(3)]


def make(path, count, noise, wrong):
    """Cameras that turn round, each related to the next four."""
    cameras = [times(turn(anywhere(), 0.3 * random.random()), turn((0, 1, 0), 2 * math.pi * k / count))
               for k in range(count)]
    lines = []
    for i in range(count):
        for step in range(1, 5):
            j = (i + step) % count
            relation = times(cameras[j], transposed(cameras[i]))
            angle = random.uniform(0.3, 1.0) if random.random() < wrong else random.gauss(0, noise)
            relation = times(turn(anywhere(), angle), relation)
            numbers = [v for row in relation for v in row]
            weight = random.randint(50, 900) / 1024  # as a float has it exactly
            lines.append(" ".join(map(repr, [i, j, weight, *numbers])))
    path.write_text("\n".join(lines) + "\n")


def main():
    for name, text in STUBS.items():
        (WORK / "stubs" / name).parent.mkdir(parents=True, exist_ok=True)
        (WORK / "stubs" / name).write_text(text)
    source = UPSTREAM / "aliceVision" / "multiview" / "rotationAveraging" / "l2.cpp"
    built = subprocess.run(["/usr/bin/clang++", "-std=c++20", "-O2", "-w", "-DEIGEN_MAX_ALIGN_BYTES=0",
                            "-DEIGEN_MAX_STATIC_ALIGN_BYTES=0", f"-I{WORK / 'stubs'}", f"-I{UPSTREAM}", f"-I{EIGEN}",
                            str(ROOT / "baseline" / "rotation_averaging.cpp"), str(source), "-o", str(DRIVER)])
    if built.returncode:
        sys.exit("upstream's side does not build")
    random.seed(4)
    failed = False
    for name, count, noise, wrong in (("exact", 12, 0, 0), ("noise", 30, 0.01, 0), ("wrong ones", 40, 0.005, 0.08)):
        relations = WORK / (name.replace(" ", "_") + ".txt")
        make(relations, count, noise, wrong)
        found = [[list(map(float, line.split())) for line in
                  subprocess.run([program, relations], check=True, capture_output=True, text=True).stdout.splitlines()]
                 for program in (DRIVER, PORT)]
        assert [r[0] for r in found[0]] == [r[0] for r in found[1]] and len(found[0]) == count
        worst = max(math.dist(a[1:], b[1:]) / math.sqrt(2) for a, b in zip(*found))
        failed |= worst > LIMIT
        print(f"{name}: {count} cameras, at most {worst:.1e} radians apart{'' if worst <= LIMIT else '  TOO FAR'}")
    sys.exit(failed)


if __name__ == "__main__":
    main()
