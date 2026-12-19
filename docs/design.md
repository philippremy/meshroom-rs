# Design

Based on upstream `fd2149bba`.

## Size

- **Programs:** 116 in scope. Left out: `depthMapEstimation`, `depthMapFiltering`, `hardwareResources` (CUDA) and `computeUncertainty` (UncertaintyTE).
- **Code:** about 156k lines of library code without DepthMap, plus 39k in the programs, 17k of bundled VLFeat (`nonFree/sift`) and 3k in `src/dependencies`.

## Crates

Upstream has about 45 modules. Cargo forbids cycles between crates, so I grouped them by their actual `#include` graph and checked that this grouping has none.

| Crate | Upstream modules | Depends on |
| --- | --- | --- |
| `av-core` | system, stl, utils, numeric | |
| `av-solver` | none: what upstream uses Ceres for (a prototype) | |
| `av-cli` | cmdline (and logging setup) | core |
| `av-image` | image, lensCorrectionProfile, sensorDB, imageMasking | core |
| `av-robust` | robustEstimation, graph | core |
| `av-features` | feature | core, image |
| `av-camera` | camera, geometry | core, image, robust |
| `av-multiview` | multiview, linearProgramming | core, robust, camera |
| `av-sfmdata` | sfmData, sfmDataIO | core, image, camera, features |
| `av-ingest` | cameraInit, dataio, featureEngine, imageProcessing, keyframe | sfmdata and below |
| `av-mesh` | mesh, mvsData, mvsUtils, fuseCut, sfmMvsUtils | sfmdata and below |
| `av-hdr` | hdr | sfmdata and below |
| `av-photometry` | photometricStereo, lightingEstimation, sphereDetection | sfmdata and below |
| `av-matching` | matching, matchingImageCollection, imageMatching, voctree, track | ingest, multiview and below |
| `av-sfm` | sfm, calibration | matching and below, solver |
| `av-panorama` | panorama, colorHarmonization | matching and below |

- One change from upstream is needed: `sfmData/MeshPointFetcher.hpp` moves into `av-mesh`. It causes the only cycle outside DepthMap, and only `sfmExpanding` and `sfmBootstrapping` use it.
- Anything that needs a C or C++ library (Alembic, OpenCV, ONNX, Embree, CCTag, AprilTag) goes behind a feature or into its own `-sys` crate, so the pure-Rust crates build without a C++ toolchain.

## Programs

Upstream installs each program as `aliceVision_<name>` with a version suffix. The port is one binary, `alicevision`, which runs the program named by the link it was started through.

## Dependencies

Each is decided individually. C and C++ libraries are avoided where possible, even if results then differ.

### Decided

| Upstream | Choice |
| --- | --- |
| VLFeat SIFT | ported to Rust (`av-features`), with bit-exact results; AliceVision's code around it only has to give the same results |
| Eigen | `nalgebra`; `faer` may be looked at later |
| Eigen's `JacobiSVD` | our own one-sided Jacobi (`av_core::svd`), see "To revisit". `nalgebra`'s SVD is wrong in the sixth digit or later for a few matrices in ten thousand |
| Boost.ProgramOptions | `clap`. Compatible with upstream's syntax, with improvements such as better help. |
| USD | `openusd` (pure Rust); upstream reads what it writes, and the reverse |
| Assimp, for PLY point clouds | `ply-rs-bw` |
| OpenImageIO, for image sizes | `imagesize`, the same as upstream on JPEG, PNG and TIFF |
| OpenImageIO, for pixels | `image` (JPEG, PNG, TIFF, WebP; pure Rust), bit-exact with the baseline on photos: `baseline/compare_decode.py`, to be rerun after upgrading it. EXR through `exr`. |
| OpenColorIO | `ocio`, pinned: a two months old Rust port, matching the baseline to the last bit for sRGB and linear. `opencolorio-rs` does not build on macOS. |
| OpenImageIO, for metadata | `kamadak-exif` for EXIF, `exr` for EXR headers; the JFIF and PNG resolution fields are read by hand |
| Camera RAW | later, with its own decoder; `cameraInit` refuses RAW files until then |
| Expat, for lens correction profiles | later; `cameraInit` refuses `--lensCorrectionProfileInfo` until then |
| `std::hash`, for IDs | `xxhash-rust` (XXH64) |
| Boost.Log | `tracing` with `tracing-subscriber` |
| Boost.JSON, PropertyTree | `serde_json` |
| `std::regex` | `regex` |
| Exceptions | `thiserror` in the libraries, `anyhow` in the programs |
| TBB, OpenMP | `rayon` |
| FLANN | our own randomised k-d forest, built the same way as FLANN's; matches differ, recall is about the same |
| SIMD | `std::arch`, picked at run time: dot products on arm64, AVX2 on x86_64 |
| LEMON, for tracks | our own union-find: the numbering of tracks comes from how LEMON's lists them, which no crate reproduces |
| `system::MemoryInfo` | `sysinfo` |
| Boost.Geometry, for the area of a convex hull | our own, some twenty lines |
| Boost.JSON, for tracks files | `serde` derive over `serde_json`: they are large, and it needs no tree of generic values |
| Alembic | deferred. Later: compile it from source (it needs Imath, also compiled; HDF5 is not needed) and reach it through a C++ bridge crate or a small C API covering what AliceVision uses. |

The rest of this section lists candidates.

### Straightforward

| Upstream | Crate |
| --- | --- |
| Boost.Graph, LEMON | `petgraph` |
| nanoflann | `kiddo` |
| E57Format | `e57` |
| Expat | `roxmltree`, `quick-xml` |

### To discuss: the choice changes the numbers or the files

| Upstream | Options | Concern |
| --- | --- | --- |
| Ceres | our own loop on `faer` (`av-solver`, a prototype: see "Bundle adjustment" below), `ceres-solver` (bindings), or `apex-solver` / `tiny-solver` (Rust) | A different solver gives different bundle adjustment results. |
| Geogram (3D Delaunay) | C++ shim, or a Rust crate such as `axiolid-tetrahedralize` (two months old) | A different tetrahedralisation gives a different mesh. |
| Clp / Osi | `highs`, `clarabel`, `good_lp` | Another solver can return another optimum. |
| LibRaw | bind its C API, or `rawler` | Raw development differs a lot between decoders. |

### To revisit

Provisional code that stands in until a choice above is made.

| When | What | Where |
| --- | --- | --- |
| The solver for bundle adjustment is chosen | Replace our own small Levenberg-Marquardt, which refines the homographies of `homography_growing` in upstream's place for Ceres, or decide to keep it | `av-matching/src/geometry/provisional_lm.rs` |
| The solver for bundle adjustment is chosen | If `faer` stays in the build (`av-solver` uses it), take its SVD instead of our own | `av-core/src/svd.rs` |
| `sfmExpanding` runs, so the effect on a reconstruction can be measured | With `--filterTrackForks False`, as Meshroom passes it, `tracksBuilding` keeps upstream's arbitrary choice between two features of one image. Decide whether to keep it, drop that image from the track, or drop the track; and measure the duplicate filter of `featureMatching` again on Meshroom's chain, which keeps such tracks | `av-matching/src/tracks.rs`, `matches.rs` |

### No good crate

| Upstream | Options |
| --- | --- |
| CCTag | C++ shim. |
| Embree | bind its C API ourselves (`embree4-rs` is alpha). |
| Assimp | `russimp-ng` has few users; `tobj` and `gltf` cover only some formats. |
| OpenMesh, MeshSDFilter | port the parts that are used. |
| OpenCV | `opencv` bindings, which need an installed OpenCV. |
| ONNX Runtime | `ort` binds Microsoft's C++ runtime; a Rust runtime such as `tract` needs testing with the models used. |

Crate versions and download counts were checked on crates.io on 2026-12-18. That shows they exist and are used, not that they do our job.

## Meshroom

Rewriting Meshroom itself is analysed in [meshroom.md](meshroom.md).

- **Arguments.** Meshroom passes `--name value`. Strings are quoted, booleans are `True` or `False`, and lists are either several space-separated values or one joined string. Upstream parses with Boost.ProgramOptions defaults, which also accept `1`/`0` and abbreviated option names, and it has no `--help`.
- **`clap` is enough for these.** Tried on `clap` 4: `infer_long_args`, `allow_negative_numbers` and a custom boolean parser cover the forms above. It doesn't recognise negative numbers with an exponent (`-1e-05`, as Python prints small values), so those must be rewritten without one before parsing. `allow_hyphen_values` is no substitute: list options then swallow the options after them.
- **Pipeline.** `photogrammetry.mgt` runs TracksBuilding, RelativePoseEstimating, SfMBootStrapping and SfMExpanding rather than `incrementalSfM`, and passes its own node defaults. Ports after the first should follow that chain; `baseline/reference_chain.sh` runs it, as far as it is ported, on the outputs of `baseline/reference.sh`.
- **Python.** Many node files import `pyalicevision` at the top, mostly only `parallelization`, which is pure Python (`src/aliceVision/python/parallelization.py`). Real bindings are used inside `LdrToHdr*`, `SfMFilter`, `SfMChecking`, `SfMPoseFlattening`, `SfMRigApplying`, `IntrinsicsEditing` and `ExtractMetadata`; of these, the shipped templates use `LdrToHdr*` and `SfMFilter`. The baseline has no bindings (SWIG is off).

## Matching upstream's numbers

- **Test each program on the baseline's inputs**, so that differences don't add up across stages.
- **Compare in two tiers:** math we port within tolerances; where a crate replaces a C++ library, by quality (cameras reconstructed, reprojection error).
- **Bit equality is not realistic.** AppleClang fuses multiply-add on arm64 and Rust doesn't. We need tolerances per algorithm.
- **Random sampling can match.** Seeds default to a fixed value, and `mt19937` is fully specified. `std::uniform_int_distribution` and `std::shuffle` are not, so we would port libc++'s versions.
- **IDs.** Upstream builds view, intrinsic, rig and image group IDs with `std::hash`, which differs between platforms. The port's are XXH64 over an encoding of its own (`av_core::IdHasher`), so comparisons match views by image path and intrinsics by content.

## Upstream bugs and quirks

Upstream's bugs are fixed in the port unless we decide to keep one. Both kinds are listed in [upstream-quirks.md](upstream-quirks.md). What the port cannot do yet is listed in [gaps.md](gaps.md).

## First port

`convertSfMFormat`. It exercises `av-core`, `av-cli`, `av-camera` and `av-sfmdata` and involves no numeric solver.

- **Done:** `.sfm` and `.json`, including older format versions, `.usda`, `.usdc` and `.usd` (Meshroom's default output is `.usda`, with the landmarks in a `.usdc` layer next to it), `.ply` and `.baf`, and reading ground truth datasets.
- **Missing:** `.abc` (see [gaps.md](gaps.md)).

`baseline/compare_convert.py` compares it with upstream: apart from the fixes in [upstream-quirks.md](upstream-quirks.md), the numbers are identical, except what upstream recomputes from a pose (within 1e-12).

`baseline/reference.sh` produces examples of the formats.

## Second port

`cameraInit`, in `av-image` (metadata, sensor database), `av-ingest` and the program.

View and intrinsic IDs differ from upstream's (see above). A view ID still depends on what upstream's depends on: file type and name, serial numbers, date, image size, and the folder or the file's modification time when the metadata says too little.

`baseline/compare_camera_init.py` compares it with upstream: apart from the fixes, views, metadata and intrinsics are the same. The sensor database is upstream's `cameraSensors.db`, which the baseline downloads; the port does not ship it.

## Third port

`featureExtraction`, in `av-features` (describers, `.feat` and `.desc` files), `av-ingest` (masks, fisheye circles, scheduling) and the program.

It differs from upstream in how it works, besides the fixes:

- **Equal ranks** keep their order, where upstream's sorting is arbitrary. Files list such features in another order, and at a limit another orientation of a point may be kept.
- **Memory and threads.** As many images are processed at once as fit in half of the installed memory, or in `--maxMemoryAvailable`; upstream asks what is free, which on macOS is very little. `--parallelImages` sets the number instead. The work within an image is also shared between threads, and the results do not depend on how many there are. The large buffers are reused from one image to the next: macOS's allocator does not reuse freed blocks of that size well, and memory grew with every image.

`baseline/compare_features.py` compares it with upstream. Features are matched by their `.feat` line and descriptor, since the order within equal ranks differs (upstream's comes from libc++'s `std::sort`, so a Linux build would differ too). Matched features are the same byte for byte. Per case, up to 8 are not matched: another orientation of a point kept at a limit, and keypoints on the last row. `AdaptiveToMedianVariance` matches in the same way.

## Fourth port

`imageMatching`, in `av-matching` (selecting pairs, the pair file) and the program. The vocabulary tree and frustum methods are not ported (see [gaps.md](gaps.md)).

`baseline/compare_image_matching.py` compares it with upstream on the same scenes: apart from the fixes, the pair files are identical, and combined scenes hold the same values.

## Fifth port

`featureMatching`: the search and the geometric filtering in `av-matching`, solvers and kernels in `av-multiview`, AC-RANSAC, LO-RANSAC and libc++'s random numbers in `av-robust`, undistortion in `av-camera`.

- **Search.** `BRUTE_FORCE_L2` is exact and compares four queries with four descriptors at a time; upstream adds up distances in single precision, about ten times slower. `ANN_L2` builds four randomised k-d trees for each image, seeded by the view, and compares 128 descriptors per query, as upstream sets FLANN up. Both cascade hashing methods are upstream's.
- **Repeatable.** The results do not depend on the number of threads, nor on how the pairs are split into chunks, except for `FAST_CASCADE_HASHING_L2` (see [upstream-quirks.md](upstream-quirks.md)). Each pair's geometry is seeded as upstream seeds it.
- **Numbers.** The random numbers are upstream's, so both sample the same points from the same matches. The results still part: the errors of the sampled points are rounding noise, their order decides which points later samples take, and a change in the 13th digit of the input moves the port's own inliers by as much as they differ from upstream's.

`baseline/compare_matching.py` compares it with upstream, option by option, and runs the geometric filtering on upstream's own putative matches through the `filter_matches` example. On the six Monstree images:

| Stage | Agreement |
| --- | --- |
| Exact search | the same search, but the duplicate filters keep different matches: 95% shared |
| `ANN_L2` | finds 92% of the port's exact matches; upstream's finds 93% of upstream's |
| Cascade hashing | likewise 69%; upstream 68% |
| Fundamental and homography filters, same input | 97 to 99% of the matches shared |
| Homography growing, upstream's putative matches | 80% shared, as many matches; not quite the same input, as match files hold no distance ratios and the seeds grow in another order |

On 149 pairs of `dspsift` features (20,000 per image, Apple M4 Pro), a run with an approximate method takes about half of upstream's time, with about the same memory or less; the exact search takes 8 s, upstream's 93 s.

Upstream's `incrementalSfM` reads the port's match files, in one file or one for each view, and places all six cameras. Its landmarks:

| Matches from | `ANN_L2` | Exact search |
| --- | --- | --- |
| upstream | 8435 | 8483 |
| the port | 8451 | 8532 |

The duplicate filter matters here. Dropping only matches identical in both points, as the port first did, leaves one point matched to two places, and 2% of the landmarks were lost to the contradictory tracks.

## Sixth port

`tracksBuilding`: tracks and the reading of match files in `av-matching`.

Later programs refer to tracks by number, so the tracks are numbered as upstream numbers them, and a track with two features of one view keeps the same one (see [upstream-quirks.md](upstream-quirks.md)).

`baseline/compare_tracks.py` compares it with upstream on the same matches: every track has the same number, features, positions and scales, and upstream's `relativePoseEstimating` gives the same output from either file. On 41 views with 142,000 matches (65,600 tracks) it takes 0.65 s and 48 MB, upstream 1.2 s and 262 MB.

## Seventh port

`relativePoseEstimating`: the first of `av-sfm`, with the spherical kernels and solvers in `av-multiview` and the estimation on distances in `av-robust`.

The estimation is random, and which sample wins depends on rounding, so it cannot match upstream pair for pair. `baseline/compare_relative_poses.py` therefore also runs the port on the same tracks with positions changed in the 13th digit. On six Monstree images, over six sets of options, the port differs from upstream in 33 pairs' rotations (by more than 0.0001°), and from itself moved in 27 to 35; the other pairs agree to about 1e-11. Those that differ do so by up to 1.3°. Rotation-only fits agree throughout. Upstream's `sfmBootstrapping` reads the port's file and starts from the same pair.

The comparison of the models was made with upstream's two bugs reproduced, which were then fixed one at a time (see [upstream-quirks.md](upstream-quirks.md)):

- The area fix changes scores by up to 0.05 and nothing else. In the Meshroom case another pair scores best; `sfmBootstrapping` does not read the score, so the start of a photogrammetry reconstruction is not affected.
- The pixel probability fix changes nothing at the default threshold of 4 pixels, and 4 of 14 models with `--distanceThreshold 0`.

On 41 views (298 pairs, 65,600 tracks) it takes 0.4 s and 80 MB, upstream 1.0 s and 404 MB.

## Eighth port

`sfmBootstrapping`, its `classic` method: the choice of the first pair and its points in `av-sfm`. The other methods wait for decisions (see [gaps.md](gaps.md)).

Nothing in it is random, and `baseline/compare_bootstrap.py` asks for the same pair and the same scene. Over its cases, and on 41 views, both choose alike, with the same landmarks and observations, and numbers equal to about 1e-14. Upstream's `sfmExpanding` reads the port's `bootstrap.usda` and, on six images, reconstructs the same number of cameras and landmarks as from upstream's. On 41 views it takes 0.1 s and 81 MB, upstream 0.8 s and 405 MB.

Porting it showed that `nalgebra`'s SVD is not accurate enough: three of 2221 points were off by up to 7e-7. All SVDs are now `av_core::svd`. Geometric filtering in `featureMatching` takes 2.4 s instead of 1.9 s on 41 views (the whole program still about half of upstream's time), and its results agree with upstream's as closely as before.


## Bundle adjustment (prototype)

No program uses it yet. `av-solver` repeats what Ceres 2.2 does with the options upstream sets: Levenberg-Marquardt in a trust region, parameters with their own update rule, bounds with a projected line search, the Huber loss, and the points taken out of the linear system first. Of `faer` it uses the dense factorisations, about 30 more crates. `av-sfm/src/bundle.rs` poses a scene to it as upstream's `BundleAdjustmentCeres` does.

`baseline/compare_bundle_adjustment.py` gives both the same scene. On seven of its eight cases, from 2,640 to 188,273 observations, both take the same steps with costs equal to about 1e-10. The eighth starts so far from the solution that upstream does not agree with itself when its points move in their thirteenth digit; the two agree there as far as upstream does with itself. Ceres inverts each point's matrix by cofactors, which the port does too: with a Cholesky factorisation it was steadier on that case than upstream, and over nine starts ended about 12% higher.

On 41 views (188,273 observations), 50 iterations with bounds, the solver's own time and the whole process's memory:

| | Solving, 1 thread | Solving, 12 threads | Peak memory |
| --- | --- | --- | --- |
| Upstream | 22.5 s | 10.7 s | 1.5 to 1.8 GB |
| Port | 9.4 s | 3.5 s | 0.6 GB |

The port gives the same result with any number of threads; upstream does not. Its derivatives are written out and take a seventh of the time of upstream's. Its linear step takes three times as long as upstream's on one thread (6.2 s against 2.1 s), and is what to speed up next.
