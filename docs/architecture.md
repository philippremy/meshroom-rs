# Architecture

meshroom-rs is one Cargo workspace. Meshroom, the interface, runs programs that do the work and hands files from one to the next. Those programs are a rewrite of AliceVision's, with the same names, options and file formats.

```
Meshroom, meshroom_batch, meshroom_compute     the interface and its command line
        | starts one for each task
MeshroomWorker                                 loads a plugin's library and runs a program of it
        |
plugins/                                       the programs: AliceVision's, segmentation, depth, ...
        |
crates/av-*                                    the libraries the programs are made of
```

- **A program for each task.** One can be stopped, crash or run out of memory without Meshroom. While it runs it reports progress, log and use of the computer to Meshroom ([telemetry](agents/telemetry.md)).
- **One library for all of AliceVision's programs.** Outside of Meshroom's packages the same programs are one executable, `alicevision`, run through links named `aliceVision_<name>` ([programs](agents/programs.md)).
- **The interface computes nothing itself.** It reads the programs' files with the `av-*` crates; none of these depends on it.

## Folders

| Folder | What |
| --- | --- |
| `crates/` | Libraries, and Meshroom's executables |
| `plugins/` | What Meshroom loads, in the same workspace |
| `tools/bundler` | Makes Meshroom's packages: `cargo bundler --help` |
| `baseline/` | Builds upstream and compares the port with it |
| `test-data/` | A submodule with the tests' large files, fetched when wanted |
| `licenses/` | Notices of the projects the port is derived from |
| `api/` | Reserved, see [below](#a-c-api-later) |

## Crates

Each has the modules of upstream that belong together. A crate may use those above it in this table; cycles are not possible.

| Crate | What | Upstream modules |
| --- | --- | --- |
| `av-core` | Identifiers, hashing, versions, named enums, formatting numbers | stl, utils |
| `av-numeric` | Singular values, random numbers, projection matrices, hulls, angles | numeric |
| `av-system` | Progress, the check of the processor | system |
| `av-solver` | Least squares, as Ceres does them | none |
| `av-image` | Reading and writing images, color, filters, camera sensors | image, sensorDB, imageMasking |
| `av-video` | Reading videos with the system's decoder | none |
| `av-gpu` | Which GPU runtimes are built in | none |
| `av-alembic` | Alembic files | none |
| `av-telemetry` | What a running program tells Meshroom | none |
| `av-cli` | Command lines and logging | cmdline |
| `av-graph` | Connected parts, disjoint sets, the minimum cut | graph |
| `av-robust` | RANSACs | robustEstimation |
| `av-camera` | Camera models and distortion | camera, geometry |
| `av-features` | Finding and describing features | feature |
| `av-multiview` | Geometry of several views, averaging rotations | multiview, linearProgramming |
| `av-sfmdata` | Scenes and their file formats | sfmData, sfmDataIO |
| `av-ingest` | Images to views, intrinsics and features; laser scans | cameraInit, dataio, featureEngine |
| `av-imageproc` | The steps of `imageProcessing` | imageProcessing |
| `av-keyframe` | Choosing frames of a video, optical flow | keyframe |
| `av-calibration` | Checkerboards, distortion of lenses, color charts | calibration |
| `av-hdr` | Merging exposures | hdr |
| `av-matching` | Pairs of images, matches, tracks | matching, matchingImageCollection, imageMatching, voctree, track |
| `av-mvs` | Cameras, tiles and depth maps of dense reconstruction | mvsData, mvsUtils |
| `av-depthmap` | Depth maps, on the GPU | depthMap |
| `av-mesh` | Meshes, their formats, texturing | mesh, sfmMvsUtils |
| `av-fusecut` | Depth maps or scans to a mesh | fuseCut |
| `av-sfm` | Structure from motion | sfm |
| `av-panorama` | Panoramas | panorama, colorHarmonization |
| `av-testdata` | Finds `test-data`, for tests only | none |

| Crate | What |
| --- | --- |
| `meshroom` | The interface |
| `meshroom-cli` | `meshroom_batch` and `meshroom_compute` |
| `meshroom-core` | Projects, nodes, the cache, computing; no interface |
| `meshroom-worker` | `MeshroomWorker` |
| `meshroom-plugin` | What a plugin's library exports |

## Plugins

`alicevision` has the ported programs, `segmentation`, `depth`, `depth-fill` and `scene-preview` nodes of their own, each with its program. `neural` is a library that the first two of these share; it is not in `crates/`, or every build would contain its large dependencies. See [plugins](plugins.md).

## A C API, later

`api/` is reserved for one dynamic library with a C API, and thin C++ targets with upstream's names on top of it. Nothing is built there now. It may use `crates/`; no crate may depend on it. What the code needs before that is in [better abstractions](abstraction.md).

## More

The details are in [agents](agents/README.md), by topic.
