#!/usr/bin/env python3
"""Compares how a panorama is joined with upstream's: the distances to borders, the filling around
images, the first labels, the graph cut, and all of panoramaCompositing for each way of blending, on
made-up images that differ in brightness and in things only one of them shows.

Does not need the baseline, only upstream's sources in tmp/upstream/AliceVision and Eigen's
headers: those in tmp/eigen/eigen-3.4.0, or the folder that EIGEN names. What upstream takes from
Boost, OpenImageIO and its scene files is written here: in Boost's place, a maximum flow whose
source side is what the source still reaches, as in Boost's.

    cargo build --release -p av-panorama --example panorama_stages
    python3 -I baseline/compare_panorama.py
"""

import array
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
UPSTREAM = ROOT / "tmp" / "upstream" / "AliceVision" / "src"
EIGEN = pathlib.Path(os.environ.get("EIGEN", ROOT / "tmp" / "eigen" / "eigen-3.4.0"))
WORK = ROOT / "tmp" / "compare_panorama"
DRIVER = WORK / "panorama_stages"
PORT = ROOT / "tmp" / "target" / "release" / "examples" / "panorama_stages"

LOGS = "".join(f"#define ALICEVISION_LOG_{x}(x)\n" for x in ("TRACE", "DEBUG", "INFO", "WARNING", "ERROR"))
STUBS = {
    "boost/math/constants/constants.hpp": """#pragma once
namespace boost::math { template<class T> constexpr T pi() { return T(3.141592653589793238462643383279502884L); }
namespace constants { using boost::math::pi; } }
""",
    "aliceVision/config.hpp": "#pragma once\n#define ALICEVISION_HAVE_OPENMP 0\n#define ALICEVISION_IS_DEFINED(x) x\n",
    "aliceVision/half.hpp": "#pragma once\n#define HALF_MAX 65504.0\n",
    "OpenImageIO/imagebufalgo.h": "#pragma once\n",
    "aliceVision/system/Logger.hpp": "#pragma once\n#include <sstream>\n" + LOGS,
    "aliceVision/image/io.hpp": """#pragma once
#include <aliceVision/image/Image.hpp>
#include <aliceVision/types.hpp>
#include <string>
namespace oiio { struct TypeDesc { enum { UNKNOWN }; };
struct ParamValue { ParamValue(const char*, int) {} };
struct ParamValueList { std::string get_string(const char*, const char* other) const { return other; }
void remove(const char*, int, bool) {} void push_back(const ParamValue&) {} }; }
namespace aliceVision::image {
enum class EStorageDataType { Float, Half, HalfFinite, Auto };
enum class EImageColorSpace { NO_CONVERSION };
inline EImageColorSpace EImageColorSpace_stringToEnum(const std::string&) { return {}; }
struct ImageReadOptions { ImageReadOptions(EImageColorSpace) {} };
struct ImageWriteOptions { ImageWriteOptions& fromColorSpace(EImageColorSpace) { return *this; }
ImageWriteOptions& toColorSpace(EImageColorSpace) { return *this; }
ImageWriteOptions& storageDataType(EStorageDataType) { return *this; } };
void readImage(const std::string&, Image<RGBfColor>&, const ImageReadOptions&);
void readImage(const std::string&, Image<float>&, const ImageReadOptions&);
void readImageDirect(const std::string&, Image<unsigned char>&);
void readImageDirect(const std::string&, Image<IndexT>&);
inline oiio::ParamValueList readImageMetadata(const std::string&) { return {}; }
void writeImage(const std::string&, const Image<RGBAfColor>&, const ImageWriteOptions&, const oiio::ParamValueList&); }
""",
}

SCENE = """#pragma once
#include <aliceVision/panorama/panoramaMap.hpp>
#include <aliceVision/panorama/compositer.hpp>
#include <aliceVision/panorama/alphaCompositer.hpp>
#include <aliceVision/panorama/laplacianCompositer.hpp>
#include <filesystem>
#include <memory>
using namespace aliceVision;
namespace fs = std::filesystem;
namespace aliceVision::sfmData {
struct View { std::map<std::string, std::string> metadata;
View(const std::string& name) { metadata["AliceVision:warpedPath"] = name; }
const View& getImage() const { return *this; } const auto& getMetadata() const { return metadata; } };
struct SfMData { std::map<IndexT, std::shared_ptr<View>> views; const auto& getViews() const { return views; } }; }
"""

FLOW = """
class MaxFlow_AdjList
{
    struct Edge { int to; double left; };
    std::vector<Edge> edges;
    std::vector<std::vector<int>> out;
    std::vector<int> level, next;
    int S, T;
    bool search()
    {
        std::fill(level.begin(), level.end(), -1);
        std::vector<int> queue{S};
        level[S] = 0;
        for (std::size_t k = 0; k < queue.size(); ++k)
            for (int e : out[queue[k]])
                if (edges[e].left > 0 && level[edges[e].to] < 0)
                {
                    level[edges[e].to] = level[queue[k]] + 1;
                    queue.push_back(edges[e].to);
                }
        return level[T] >= 0;
    }
    bool push()
    {
        std::vector<int> path;
        int at = S;
        while (at != T)
        {
            bool found = false;
            for (; next[at] < int(out[at].size()); ++next[at])
            {
                const Edge& edge = edges[out[at][next[at]]];
                if (edge.left > 0 && level[edge.to] == level[at] + 1) { found = true; break; }
            }
            if (found) { path.push_back(out[at][next[at]]); at = edges[path.back()].to; }
            else if (path.empty()) return false;
            else { at = edges[path.back() ^ 1].to; path.pop_back(); ++next[at]; }
        }
        double most = 1e300;
        for (int e : path) most = std::min(most, edges[e].left);
        for (int e : path) { edges[e].left -= most; edges[e ^ 1].left += most; }
        return true;
    }
  public:
    explicit MaxFlow_AdjList(std::size_t count) : out(count + 2), level(count + 2), S(int(count)), T(int(count) + 1) {}
    void addEdge(int a, int b, float there, float back)
    {
        out[a].push_back(int(edges.size())); edges.push_back({b, there});
        out[b].push_back(int(edges.size())); edges.push_back({a, back});
    }
    void addNodeToSource(int n, float v) { addEdge(S, n, v, v); }
    void addNodeToSink(int n, float v) { addEdge(n, T, v, v); }
    void compute() { while (search()) { next.assign(out.size(), 0); while (push()) {} } }
    bool isSource(int n) const { return level[n] >= 0; }
};
"""

# What the port does otherwise, for upstream's is wrong (docs/upstream-quirks.md). divide: one
# pixel short. isSource: asked for pixels without a node. weights: not cut as the image is, for
# alpha. nscaledX: labels are not looked for on the other side of the panorama's border.
FIXES = {
    "boundingBox.hpp": [("int nwidth = getRight() - sleft;", "int nwidth = getRight() + 1 - sleft;"),
                        ("int nheight = getBottom() - stop;", "int nheight = getBottom() + 1 - stop;")],
    "graphcut.hpp": [("if (gc.isSource(id))", "if (id >= 0 && gc.isSource(id))")],
    "processImage.hpp": [("            source = image::Image<image::RGBfColor>();",
                          """            if (needWeights) { image::Image<float> part(cutBoundingBox.width, cutBoundingBox.height);
            part = weights.block(cutBoundingBox.top, cutBoundingBox.left, cutBoundingBox.height, cutBoundingBox.width);
            weights = part; }
            source = image::Image<image::RGBfColor>();"""),
                         ("int nscaledX = scaledX + l;",
                          "int nscaledX = (scaledX + l + panoramaLabels.width()) % panoramaLabels.width();")],
}


def without(text, start, end):
    """The text without what is from `start` to before `end`."""
    a = text.index(start)
    return text[:a] + text[text.index(end, a):]


def sources():
    """Upstream's sources, without what needs its cache of tiles, its cameras and Boost."""
    folder = WORK / "source" / "aliceVision" / "panorama"
    folder.mkdir(parents=True, exist_ok=True)
    texts = {}
    names = ["boundingBox.cpp", "boundingBox.hpp", "distance.cpp", "distance.hpp", "feathering.cpp", "feathering.hpp",
             "gaussian.cpp", "gaussian.hpp", "imageOps.cpp", "imageOps.hpp", "laplacianPyramid.cpp",
             "laplacianPyramid.hpp", "laplacianCompositer.hpp", "alphaCompositer.hpp", "compositer.hpp", "seams.cpp",
             "seams.hpp", "graphcut.hpp", "panoramaMap.cpp", "panoramaMap.hpp"]
    for name in names:
        texts[name] = (UPSTREAM / "aliceVision" / "panorama" / name).read_text()
    texts["cachedImage.hpp"] = """#pragma once
#include <aliceVision/image/io.hpp>
#include <aliceVision/alicevision_omp.hpp>
#include <aliceVision/system/Logger.hpp>
#include <aliceVision/panorama/boundingBox.hpp>
namespace aliceVision { template<class T> class CachedImage; }
"""
    texts["coordinatesMap.hpp"] = "#pragma once\nnamespace aliceVision { class CoordinatesMap; }\n"
    texts["feathering.cpp"] = without(texts["feathering.cpp"], "bool feathering(CachedImage", "}  // namespace aliceVision")
    texts["distance.cpp"] = without(texts["distance.cpp"], "bool distanceToCenter", "static inline int f(")
    images = texts["imageOps.hpp"]
    for name in ("loopyCachedImageAssign", "loopyCachedImageExtract"):
        start = images.rindex("template", 0, images.index(name))
        images = images[:start] + images[images.index("\n}\n", start) + 3:]
    texts["imageOps.hpp"] = images
    flow = without(texts["graphcut.hpp"], "class MaxFlow_AdjList", "bool computeSeamsMap")
    flow = flow.replace("bool computeSeamsMap", FLOW + "bool computeSeamsMap", 1)
    texts["graphcut.hpp"] = "\n".join(line for line in flow.split("\n") if "#include <boost" not in line)
    main = (UPSTREAM / "software" / "pipeline" / "main_panoramaCompositing.cpp").read_text()
    texts["processImage.hpp"] = SCENE
    for start, end in (("size_t getCompositingOptimalScale", "std::unique_ptr<PanoramaMap> buildMap"),
                       ("bool processImage(", "int aliceVision_main")):
        texts["processImage.hpp"] += main[main.index(start):main.index(end)]
    for name, text in texts.items():
        for before, after in FIXES.get(name, ()):
            assert text.count(before) == 1, (name, before)
            text = text.replace(before, after)
        (folder / name).write_text(text)
    return [ROOT / "baseline" / "panorama_stages.cpp", *(folder / name for name in names if name.endswith(".cpp"))]


def build_driver():
    stubs = WORK / "stubs"
    for name, text in STUBS.items():
        (stubs / name).parent.mkdir(parents=True, exist_ok=True)
        (stubs / name).write_text(text)
    files = sources()
    command = ["/usr/bin/clang++", "-std=c++20", "-O2", "-ffp-contract=off", "-w", "-DEIGEN_MAX_ALIGN_BYTES=0",
               "-DEIGEN_MAX_STATIC_ALIGN_BYTES=0", f"-I{stubs}", f"-I{WORK / 'source'}",
               f"-I{WORK / 'source' / 'aliceVision' / 'panorama'}", f"-I{UPSTREAM}", f"-I{EIGEN}"]
    objects, running = [], []
    for source in files:
        objects.append(WORK / (source.stem + ".o"))
        running.append(subprocess.Popen([*command, "-c", str(source), "-o", str(objects[-1])]))
    if any([p.wait() for p in running]):
        sys.exit("upstream's side does not build")
    subprocess.run(["/usr/bin/clang++", *map(str, objects), "-o", str(DRIVER)], check=True)


def values(path, kind):
    found = array.array(kind)
    found.frombytes(path.read_bytes()[8:])
    return found


# How far colours may differ, by their size where above 1.
LIMITS = {"feather": 1e-5, "replace": 0, "alpha": 1e-5, "multiband": 1e-3}


def main():
    build_driver()
    failed = False
    scenes = (("small", 420, 210, 2, 3), ("wide", 900, 450, 3, 11), ("odd", 611, 305, 3, 5))
    runs = []
    for name, *numbers in scenes:
        folder = WORK / name
        for part in ("images", "upstream", "port"):
            (folder / part).mkdir(parents=True, exist_ok=True)
        subprocess.run([PORT, "make", folder / "images", *map(str, numbers)], check=True)
        runs += [subprocess.Popen([DRIVER, folder / "images", folder / "upstream"]),
                 subprocess.Popen([PORT, "run", folder / "images", folder / "port"])]
    if any([r.wait() for r in runs]):
        sys.exit("a side failed")
    for name, width, height, *_ in scenes:
        print(f"{name}: {width}x{height}")
        worst = {}
        for a in sorted(p for p in (WORK / name / "upstream").rglob("*") if p.is_file()):
            b = WORK / name / "port" / a.relative_to(WORK / name / "upstream")
            assert a.read_bytes()[:8] == b.read_bytes()[:8], f"{a} has another size"
            kind = a.parent.name if a.suffix else a.name.split("_")[0]
            if kind in LIMITS:
                x, y = values(a, "f"), values(b, "f")
                found = max(abs(p - q) / max(1.0, abs(p)) if p == p and q == q else float("inf") for p, q in zip(x, y))
                worst[kind] = max(worst.get(kind, 0), found)
                continue
            x, y = values(a, "I"), values(b, "I")
            other = sum(p != q for p, q in zip(x, y))
            limit = 0.001 if "cut" in a.name else 0
            failed |= other > limit * len(x)
            if other or kind == "labels":
                print(f"  {a.name:16}{other} of {len(x)} differ{'' if other <= limit * len(x) else '  TOO MANY'}")
        for kind, value in worst.items():
            failed |= value > LIMITS[kind]
            print(f"  {kind:16}{value:.1e}{'' if value <= LIMITS[kind] else '  TOO FAR'}")
    sys.exit(failed)


if __name__ == "__main__":
    main()
