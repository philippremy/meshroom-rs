# Design

Based on upstream `fd2149bba`.

## Size

- **Programs:** 116 in scope. Left out: `depthMapEstimation`, `depthMapFiltering`, `hardwareResources` (CUDA) and `computeUncertainty` (UncertaintyTE).
- **Code:** about 156k lines of library code without DepthMap, plus 39k in the programs, 17k of bundled VLFeat (`nonFree/sift`) and 3k in `src/dependencies`.

## Crates

Upstream has about 45 modules. Cargo forbids cycles between crates, so I grouped them by their actual `#include` graph and checked that this grouping has none.

| Crate | Upstream modules | Depends on |
| --- | --- | --- |
| `av-core` | stl, utils | |
| `av-numeric` | numeric | |
| `av-system` | system | |
| `av-solver` | none: what upstream uses Ceres for | |
| `av-cli` | cmdline (and logging setup) | core, telemetry |
| `av-telemetry` | none: Meshroom's `core/stats.py`, and the channel described under [Telemetry](#telemetry) | core |
| `av-image` | image, lensCorrectionProfile, sensorDB, imageMasking | core |
| `av-video` | none: what upstream reads videos with OpenCV for | |
| `av-graph` | graph | core |
| `av-robust` | robustEstimation | numeric |
| `av-features` | feature | core, image |
| `av-camera` | camera, geometry | core, image, robust |
| `av-multiview` | multiview, linearProgramming | robust, graph, camera, solver |
| `av-sfmdata` | sfmData, sfmDataIO | core, image, camera, features |
| `av-ingest` | cameraInit, dataio, featureEngine | sfmdata and below |
| `av-imageproc` | imageProcessing | sfmdata and below |
| `av-keyframe` | keyframe | video, ingest and below |
| `av-mvs` | mvsData, mvsUtils, the depth map filter of fuseCut | sfmdata and below |
| `av-mesh` | mesh, sfmMvsUtils | mvs and below |
| `av-fusecut` | fuseCut | mesh, graph and below |
| `av-depthmap` | depthMap | mvs and below |
| `av-hdr` | hdr | sfmdata and below, solver |
| `av-matching` | matching, matchingImageCollection, imageMatching, voctree, track | ingest, multiview, solver and below |
| `av-calibration` | calibration | sfmdata and below, solver |
| `av-sfm` | sfm | matching and below, mesh, solver |
| `av-panorama` | panorama, colorHarmonization | matching and below |

- One change from upstream is needed: `sfmData/MeshPointFetcher.hpp` moves into `av-mesh`. It causes the only cycle outside DepthMap, and only `sfmExpanding` and `sfmBootstrapping` use it.
- Anything that needs a C or C++ library (OpenCV, ONNX, Embree, CCTag, AprilTag) goes behind a feature or into its own `-sys` crate, so the pure-Rust crates build without a C++ toolchain.

## Programs

Upstream installs each program as `aliceVision_<name>` with a version suffix. The port is one binary, `alicevision`, which runs the program named by the link it was started through. `plugins/alicevision/programs.list` is the list of ported programs, with the version upstream's source gives each command line (a test compares them): `build.rs` makes the program table from it and a link `aliceVision_<name>` next to the executable (`target/<profile>/`, on every `cargo build`, `check` or `run`; links of programs removed from the list are deleted). `--version` and the log's first line give both that version and the project's, `workspace.package.version` in `Cargo.toml`, which all `av-*` crates have; AliceVision's `plugin.json` repeats it. To port a program, add a line there and the module to `src/programs/mod.rs`. Only unix makes links so far; `cargo install` installs the executable only.

In Meshroom's packages the same programs are a library in AliceVision's [plugin](plugins.md), which `plugins/alicevision/src/lib.rs` exports and a separate process, `MeshroomWorker`, loads. There are no links then. `cargo bundler alicevision` makes the executable with all its links and data, laid out as upstream installs AliceVision, to put in the place of one.

## Dependencies

Each is decided individually. C and C++ libraries are avoided where possible, even if results then differ.

### Decided

| Upstream | Choice |
| --- | --- |
| VLFeat SIFT | ported to Rust (`av-features`), with bit-exact results; AliceVision's code around it only has to give the same results |
| Eigen | `nalgebra`; `faer` may be looked at later |
| Eigen's `JacobiSVD` | `faer`'s, through `av_numeric::svd`. `nalgebra`'s SVD is wrong in the sixth digit or later for a few matrices in ten thousand |
| Boost.ProgramOptions | `clap`. Compatible with upstream's syntax, with improvements such as better help. |
| USD | `openusd` (pure Rust); upstream reads what it writes, and the reverse |
| libE57Format | `e57`, pure Rust, with its feature `crc32c` for the processor's checksum instructions |
| OpenMesh, for simplifying meshes | `meshopt-pure`, meshoptimizer in Rust; the triangles differ from OpenMesh's |
| OpenCV's `VideoCapture`, that is FFmpeg | the system's decoder (`av-video`): AVFoundation on macOS through `objc2-av-foundation`, `objc2-core-media` and `objc2-core-video`. Media Foundation on Windows through `windows`. GStreamer on Linux, from the distribution, with declarations of our own for the functions needed. Both are loaded when a video is opened, through `libloading` |
| OpenImageIO's reader of HEIC (libheif) | the system's decoder (`av-image/src/heif.rs`): ImageIO on macOS through `objc2-image-io` and `objc2-core-graphics`, the Imaging Component on Windows through `windows`, libheif on Linux, loaded when needed (`libloading`). HEVC is patented, so we ship no decoder |
| OpenImageIO's and OpenCV's image filters, for `imageProcessing` | our own (`av-image/src/filters.rs`), with the same results: `baseline/compare_filters.py` |
| OpenCV's DeepFlow | our own (`av-keyframe/src/flow.rs`), with the same scores for keyframes |
| Assimp, for PLY point clouds | `ply-rs-bw` |
| Assimp, for mesh files | `stl_io` (read STL), `gltf` and `gltf-json` (read and write glTF and GLB), `fbxcel` (write FBX) and `fbxcel-dom` (read FBX); PLY by `ply-rs-bw` to read and by hand to write; STL is written by hand (`stl_io` wants the whole list at once) |
| OpenImageIO, for image sizes | `imagesize`, the same as upstream on JPEG, PNG and TIFF |
| OpenImageIO, for pixels | `image` (JPEG, PNG, TIFF, WebP; pure Rust), bit-exact with the baseline on photos: `baseline/compare_decode.py`, to be rerun after upgrading it. EXR through `exr`. |
| OpenColorIO | `ocio`, pinned: a two months old Rust port, matching the baseline to the last bit for sRGB and linear. `opencolorio-rs` does not build on macOS. |
| OpenImageIO, for metadata | `kamadak-exif` for EXIF, `exr` for EXR headers; the JFIF and PNG resolution fields are read by hand |
| LibRaw | `rawler` (LGPL-2.1), behind the feature `lgpl`, which is on by default: see [Camera RAW](#camera-raw) |
| Boost.PropertyTree, for Papywizard's XML files | `roxmltree` |
| Expat, for lens correction profiles | later; `cameraInit` refuses `--lensCorrectionProfileInfo` until then |
| `std::hash`, for IDs | `xxhash-rust` (XXH64) |
| Boost.Log | `tracing` with `tracing-subscriber` |
| Boost.JSON, PropertyTree | `serde_json` |
| `std::regex` | `regex` |
| Exceptions | `thiserror` in the libraries, `anyhow` in the programs |
| TBB, OpenMP | `rayon` |
| Ceres, for bundle adjustment | our own Levenberg-Marquardt on `faer`'s dense factorisations (`av-solver`): see "Bundle adjustment" below |
| FLANN | our own randomised k-d forest, built the same way as FLANN's; matches differ, recall is about the same |
| SIMD | `std::arch`, picked at run time: dot products on arm64, AVX2 on x86_64; the rest is left to the compiler, for [x86-64-v3](#x86-64-v3) |
| LEMON, for tracks | our own union-find: the numbering of tracks comes from how LEMON's lists them, which no crate reproduces |
| `system::MemoryInfo` | `sysinfo` |
| Boost.Geometry, for the area of a convex hull | our own, some twenty lines |
| Boost.JSON, for tracks files | `serde` derive over `serde_json`: they are large, and it needs no tree of generic values |
| Alembic | `av-alembic`, pure Rust: an Ogawa reader and writer, with the Xform, Camera and Points schemas AliceVision uses. No HDF5. `av-sfmdata` builds the `mvg*` scene layout on top of it. |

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
| Geogram (3D Delaunay) | C++ shim, or a Rust crate such as `axiolid-tetrahedralize` (two months old) | A different tetrahedralisation gives a different mesh. |
| Clp / Osi | `highs`, `clarabel`, `good_lp` | Another solver can return another optimum. |

### To revisit

Provisional code that stands in until a choice above is made.

| When | What | Where |
| --- | --- | --- |
| Now: `tracksBuilding` keeps the best-matched feature at a fork | Measure the duplicate filter of `featureMatching` again on Meshroom's chain, which keeps such tracks | `av-matching/src/matches.rs` |

### No good crate

| Upstream | Options |
| --- | --- |
| CCTag | C++ shim. |
| Embree | bind its C API ourselves (`embree4-rs` is alpha). |
| Assimp | `russimp-ng` has few users; `tobj` and `gltf` cover only some formats. |
| OpenMesh, MeshSDFilter | port the parts that are used. |
| OpenCV | `opencv` bindings, which need an installed OpenCV. |

Crate versions and download counts were checked on crates.io on 2026-12-18. That shows they exist and are used, not that they do our job.

## x86-64-v3

On Windows and Linux, x86-64 programs are compiled for x86-64-v3 (AVX2, FMA; Intel Core from 2013 on, AMD Ryzen): `.cargo/config.toml`, for all builds, so that tests run what is shipped. Not on macOS, as Rosetta hides AVX2 unless asked. In a virtual machine or emulator that hides it, x86-64 builds do not run either (CrossOver: `ROSETTA_ADVERTISE_AVX=1`).

Measured on a Core i5-11320H under Windows, without link-time optimization, against builds for any x86-64: extracting features 1.98 times as fast, image filters 1.30, texturing 1.27, undistorting 1.09, and the depth filter 0.93 (not looked into); matching, camera positions, meshing and mesh filtering the same. All ten stages together took 246 s instead of 288 s, with the same results (meshing's not compared: random seed).

An older processor would end the programs without a word, so `av_system::check_processor!()` in each `main.rs` has the processor checked before anything else runs, and a message shown (`av-system/src/processor.rs`): on Windows in a box for Meshroom's window. On Linux it goes to the error output only, which a desktop does not show.

## Meshroom

Rewriting Meshroom itself is analysed in [meshroom.md](meshroom.md).

- **Arguments.** Meshroom passes `--name value`. Strings are quoted, booleans are `True` or `False`, and lists are either several space-separated values or one joined string. Upstream parses with Boost.ProgramOptions defaults, which also accept `1`/`0` and abbreviated option names, and it has no `--help`.
- **`clap` is enough for these.** Tried on `clap` 4: `infer_long_args`, `allow_negative_numbers` and a custom boolean parser cover the forms above. It doesn't recognise negative numbers with an exponent (`-1e-05`, as Python prints small values), so those must be rewritten without one before parsing. `allow_hyphen_values` is no substitute: list options then swallow the options after them.
- **Pipeline.** `photogrammetry.mgt` runs TracksBuilding, RelativePoseEstimating, SfMBootStrapping and SfMExpanding rather than `incrementalSfM`, and passes its own node defaults. Ports after the first should follow that chain; `baseline/reference_chain.sh` runs it, as far as it is ported, on the outputs of `baseline/reference.sh`.
- **Python.** Many node files import `pyalicevision` at the top, mostly only `parallelization`, which is pure Python (`src/aliceVision/python/parallelization.py`). Real bindings are used inside `LdrToHdr*`, `SfMFilter`, `SfMChecking`, `SfMPoseFlattening`, `SfMRigApplying`, `IntrinsicsEditing` and `ExtractMetadata`; of these, the shipped templates use `LdrToHdr*` and `SfMFilter`. The baseline has no bindings (SWIG is off).

## Telemetry

What a running program tells Meshroom, shared by every program: progress, resource use and its log, while it runs. Upstream's programs only write a log, and upstream's Meshroom samples them from outside with `psutil` (`core/stats.py`) into `<chunk>.statistics`.

- **Progress** (`av_system::progress`): a tree of weighted tasks. `av_cli::progress()` is the program's whole; a program splits it into the steps it goes through (`steps([("Read the scene", 1.0), ("Extract features", 20.0)])`), weighted by how long each takes, and a step that loops over items is given a total and counted up, from any thread (a relaxed atomic addition). Steps split again for long ones, so the whole moves on smoothly while a watcher can also show what runs now. Every program reports: it declares all its steps before the first, with a weight of 0 for those its options leave out, goes from one to the next with `then`, and ends with `av_cli::finish`, which completes the progress or logs the error. The weights are from measured times on an Apple M4 Pro, for photogrammetry of 6 to 46 images and panoramas; Meshroom shows nothing for progress without steps. It lives in `av-system`, not with the telemetry, so that library code (matching, depth maps) can be handed a step to count. Nothing is sent from there: the telemetry thread takes snapshots.
- **Resource use** (`av_telemetry::sample`): per-core CPU, memory and swap of the machine and the process's CPU and memory through `sysinfo`, and each GPU through a `GpuProbe` that the crate computing on it registers. `av-depthmap` registers one for its CubeCL device: utilization from `cubecl::Device::utilization` (CubeCL's `cubecl-monitoring`: NVML for NVIDIA, `gpu_busy_percent` for AMD on Linux, Intel's idle residency, the GPU engine counters on Windows, the `IOAccelerator`'s `PerformanceStatistics` on macOS, Apple Silicon included, read without privileges), and the program's own allocation (bytes in use, bytes reserved) from `client.memory_report`. On an M4 Pro: `Apple M4 Pro`, 4 % busy, 64 MB allocated after a 64 MB buffer.
- **The statistics file** (`av_telemetry::statistics`) is upstream's version 2, written by the program itself when `ALICEVISION_STATISTICS` names it, through a temporary file and a rename. It keeps upstream's rule of about a hundred samples (twice as far apart each time they pass a hundred) whatever the sampling interval. `gpuMemoryUsed` is what the program holds on the device, not the whole device's use as `nvidia-smi` reports it; `gpuMemoryAllocated` is added, and so is `progress`, the program's steps with when each started and finished.
- **The channel** (`av_telemetry::protocol`): JSON lines over a TCP connection on the loopback interface. Meshroom listens on a free port and gives each chunk's program `ALICEVISION_TELEMETRY=127.0.0.1:port/token`; the token is a secret of the computation plus the node and chunk, so only programs it started are heard, and the GUI finds a chunk's data without a table. The program's first line is a `hello` with the token and protocol version (1); then `log`, `progress` (a snapshot, when it changed, four times a second at most) and `sample` lines. Meshroom sends `interval` commands back on the same connection. Loopback TCP works the same on macOS, Linux and Windows with the standard library alone, and carries both directions; stdin stays unused. A program whose watcher goes away carries on unwatched; a watcher too slow for the log loses records rather than slowing the program.
- **Sampling interval**: `auto` (upstream's: every second at first) or a fixed number of seconds, from `ALICEVISION_STATISTICS_INTERVAL` at start and from Meshroom's Statistics tab while running. 0.2 s at the shortest, as CPU use is measured between two readings.
- **The program's side** is one thread (`av_telemetry::program`), started by `av_cli::parse` and finished by the binary's `main` after the program returns (a last sample, the file, what is left to send). Without the variables nothing starts. Log records reach it through a `tracing` layer next to the console's.
- **Meshroom's side** (`av_telemetry::Listener`, `meshroom_core::compute::Telemetry`): what each chunk's program reported is kept (the last progress, up to 100,000 samples and log records) and read by the GUI when drawn. Every program is also sampled from outside by `av_telemetry::Watch`, as upstream does, without its GPUs, but its samples are only kept until it has had 2 s to say hello: one that does writes the file itself and the watch stops; one that does not (upstream's, a plugin's, a `CommandLineNode`) gets the watch's file, also when it ends sooner.
- **Tests**: `av-telemetry`'s own (a program and a listener in one process, a stranger turned away, a process watched from outside), `av-depthmap`'s `the_gpu_is_in_the_samples`, and `meshroom-core`'s `telemetry` (the port's `cameraInit` and `featureExtraction` computed from Meshroom: hello, logs, progress at 100 %, samples, and the file) and `compute` (upstream's programs, sampled from outside). The end-to-end tests of the templates (`plugins/alicevision/tests`) check that each node's programs reported named steps, up to 100 %.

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
- **Also:** `.abc` (Alembic, through `av-alembic`).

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

`imageMatching`, in `av-matching` (selecting pairs, the pair file) and the program. The vocabulary tree followed ("Eleventh port"); the frustum method is not ported (see [gaps.md](gaps.md)).

`baseline/compare_image_matching.py` compares it with upstream on the same scenes: apart from the fixes, the pair files are identical, and combined scenes hold the same values.

## Fifth port

`featureMatching`: the search and the geometric filtering in `av-matching`, solvers and kernels in `av-multiview`, AC-RANSAC, LO-RANSAC and libc++'s random numbers in `av-robust`, undistortion in `av-camera`.

- **Search.** `BRUTE_FORCE_L2` is exact and compares four queries with four descriptors at a time; upstream adds up distances in single precision, about ten times slower. `ANN_L2` builds four randomised k-d trees for each image, seeded by the view, and compares 128 descriptors per query, as upstream sets FLANN up. Both cascade hashing methods are upstream's.
- **Homography growing** refines each homography with `av-solver`, as upstream does with Ceres. A small optimiser of our own stood in until the solver was chosen; with it, 80% of the matches were shared.
- **Repeatable.** The results do not depend on the number of threads, nor on how the pairs are split into chunks, except for `FAST_CASCADE_HASHING_L2` (see [upstream-quirks.md](upstream-quirks.md)). Each pair's geometry is seeded as upstream seeds it.
- **Numbers.** The random numbers are upstream's, so both sample the same points from the same matches. The results still part: the errors of the sampled points are rounding noise, their order decides which points later samples take, and a change in the 13th digit of the input moves the port's own inliers by as much as they differ from upstream's.

`baseline/compare_matching.py` compares it with upstream, option by option, and runs the geometric filtering on upstream's own putative matches through the `filter_matches` example. On the six Monstree images:

| Stage | Agreement |
| --- | --- |
| Exact search | the same search, but the duplicate filters keep different matches: 95% shared |
| `ANN_L2` | finds 92% of the port's exact matches; upstream's finds 93% of upstream's |
| Cascade hashing | likewise 69%; upstream 68% |
| Fundamental and homography filters, same input | 97 to 99% of the matches shared |
| Homography growing, upstream's putative matches | the same matches |

On 149 pairs of `dspsift` features (20,000 per image, Apple M4 Pro), a run with an approximate method takes about half of upstream's time, with about the same memory or less; the exact search takes 8 s, upstream's 93 s.

Upstream's `incrementalSfM` reads the port's match files, in one file or one for each view, and places all six cameras. Its landmarks:

| Matches from | `ANN_L2` | Exact search |
| --- | --- | --- |
| upstream | 8435 | 8483 |
| the port | 8451 | 8532 |

The duplicate filter matters here. Dropping only matches identical in both points, as the port first did, leaves one point matched to two places, and 2% of the landmarks were lost to the contradictory tracks.

### HEIC

`av-image/src/heif.rs` has the system decode the photo and reads its size and orientation itself, from the boxes of the file, which count more than EXIF. The pixels are given as stored, as for JPEG, and the metadata's `Orientation` says how to turn them. So photos taken upright and sideways share a camera. Windows and libheif 1.12 always turn the pixels, which is undone.

Before 1.18, libheif refuses the photos of newer iPhones, as extra images and metadata in them belong to two images. Those references are hidden from it (`heif/libheif.rs`). Tried on Ubuntu 22.04, 24.04 and 26.04 and Debian 12: on average, the values are 0.23 of 255 from macOS's on each. On Debian 13 and Fedora an earlier state was tried, which differs only for older versions of libheif.

The 15 photos of a wall as HEIC give the same reconstruction as the JPEGs that the phone made of them: all cameras, and focal lengths 0.2 % apart.

## Camera RAW

`av-image/src/raw.rs` develops RAW files as upstream's default, `LibRawWhiteBalancing`: black and white levels, the camera's white balance with the smallest gain 1 and what exceeds the sensor clipped, demosaicing, then the camera's matrix to linear sRGB; not turned.

**Licence.** `rawler` is under the LGPL-2.1, the rest under the MPL-2.0. Everything under the LGPL has to be behind the feature `lgpl` of `av-image`, passed on by `alicevision` and `meshroom`, all on by default. `cargo build -p alicevision --no-default-features` leaves it out (name the package: a build of the whole workspace turns on `av-image`'s own default), and RAW files are then refused. The packages include the licence's text.

**`rawler`'s parts, not its pipeline.** Its `RawDevelop` balances after demosaicing, interpolates X-Trans linearly and stops the program on sensors it does not know. The port uses its decoders, matrices and demosaicers (PPG for Bayer, Markesteijn for X-Trans, where upstream has AHD and Markesteijn) and does the rest itself.

`baseline/compare_raw.py` compares it with LibRaw 0.22 set as upstream sets it, on nine files from [raw.pixls.us](https://raw.pixls.us) (Apple M4 Pro):

- The three colours agree with LibRaw's to within 0.7 % of each other. The brightness is the same on four files and 1 to 18 % higher on five.
- As sRGB, with that brightness in it, the median difference is 0.0001 to 0.01 (0.024 on the file 18 % brighter). What else differs is the demosaicing of details one pixel wide.
- Developing takes 0.07 to 0.54 s against LibRaw's 0.21 to 7.6 s; reading size and metadata 3 to 65 ms.

## Sixth port

`tracksBuilding`: tracks and the reading of match files in `av-matching`.

Later programs refer to tracks by number, so the tracks are numbered as upstream numbers them. A track with two features of one view keeps another than upstream's (see "Track forks").

`baseline/compare_tracks.py` compares it with upstream on the same matches: every track has the same number, features, positions and scales, but for that choice at forks, and upstream's `relativePoseEstimating` reads the port's file as its own. On 41 views with 142,000 matches (65,600 tracks) it takes 0.65 s and 48 MB, upstream 1.2 s and 262 MB.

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

Porting it showed that `nalgebra`'s SVD is not accurate enough: three of 2221 points were off by up to 7e-7. All SVDs became `av_numeric::svd`, at first our own Jacobi rotations. Geometric filtering in `featureMatching` takes 2.4 s instead of 1.9 s on 41 views (the whole program still about half of upstream's time), and its results agree with upstream's as closely as before.

Once `faer` was in the build for bundle adjustment, `av_numeric::svd` took its SVD instead. It is as accurate (residuals of about 1e-15), 1.5 to 2 times slower on matrices up to 6x4, about as fast around 9x9, and 2 to 11 times faster on the 5x9 and the tall systems. The programs take as long as before, matching agrees with upstream as before, and `relativePoseEstimating` agrees with it a little better.


## Bundle adjustment

`av-solver` repeats what Ceres 2.2 does with the options upstream sets: Levenberg-Marquardt in a trust region, parameters with their own update rule, bounds with a projected line search, the Huber loss, and the points taken out of the linear system first. Of `faer` it uses the dense factorisations, about 30 more crates. `av-sfm/src/bundle.rs` poses a scene to it as upstream's `BundleAdjustmentCeres` does. It began as a prototype and was kept.

`baseline/compare_bundle_adjustment.py` gives both the same scene. On seven of its eight cases, from 2,640 to 188,273 observations, both take the same steps with costs equal to about 1e-10. The eighth starts so far from the solution that upstream does not agree with itself when its points move in their thirteenth digit; the two agree there as far as upstream does with itself. Ceres inverts each point's matrix by cofactors, which the port does too: with a Cholesky factorisation it was steadier on that case than upstream, and over nine starts ended about 12% higher.

On 41 views (188,273 observations), 50 iterations with bounds, the solver's own time and the whole process's memory:

| | Solving, 1 thread | Solving, 12 threads | Peak memory |
| --- | --- | --- | --- |
| Upstream | 22.5 s | 10.7 s | 1.5 to 1.8 GB |
| Port | 9.4 s | 3.5 s | 0.6 GB |

All camera models are handled, each with every distortion. `av-camera/src/projector.rs` has the derivatives of their projections; an `Undistortion` is constant, so it is applied to the observations beforehand, with its inverse derivative as their weight, as upstream does. `baseline/compare_derivatives.py` compares residuals and derivatives with upstream's cost function, for 23 cameras and 499 random points each: they agree to about 1e-12. It compiles upstream's camera classes by themselves and does not need the baseline.

The port gives the same result with any number of threads; upstream does not. Its derivatives are written out and take a seventh of the time of upstream's. Its linear step takes three times as long as upstream's on one thread (6.2 s against 2.1 s), and is what to speed up next.

## Ninth port

`sfmExpanding`: resection, triangulation, the outlier filters, the local adjustment strategy and the loop around them in `av-sfm`; the pose from three points and the point from several rays in `av-multiview`.

Random numbers are upstream's and each view and track is seeded as upstream seeds it, so nothing depends on the order or number of threads. Depths in tracks, meshes, rigs and temporal smoothness are not ported (see [gaps.md](gaps.md)).

`baseline/compare_expanding.py` runs both with several seeds from the same start. On six views, every seed gives the same poses and the same landmarks and observations to within two. On 41 views, over four seeds:

| | Upstream | Port |
| --- | --- | --- |
| Poses | 41 | 41 |
| Landmarks | 80,997 to 81,013 | 81,007 to 81,011 |
| Observations | 335,509 to 335,577 | 335,533 to 335,567 |
| RMS reprojection error | 1.910 to 1.913 px | 1.909 to 1.913 px |
| Focal length | 3324.37 to 3324.53 px | 3324.35 to 3324.55 px |
| Time, 12 cores | 58 s | 29 s |
| Peak memory | 3.7 to 4.1 GB | 2.6 GB (0.4 GB with `MallocLargeCache=0`: see [gaps.md](gaps.md)) |

Cameras, aligned to upstream's first run, lie within 0.008% of the scene's radius and 0.01°, for the port's seeds as for upstream's.

Most of the port's time, 17 of 27 s, is in resection: about 5,000 poses are tried against all of a view's points, one view at a time until the scene has 30.

## Tenth port

`sfmColorizing` and `sfmTransform`, which follow `sfmExpanding` in Meshroom's photogrammetry. `av-sfm` has the colors (`colorize.rs`), similarities and their robust estimation (`similarity.rs`) and the ways to choose one (`align.rs`). All methods but `from_lineup` are ported (see [gaps.md](gaps.md)).

`baseline/compare_transform.py` runs both on one scene with each method and option. On 6 and on 41 views, the colors are equal and the moved scenes agree to rounding, except where [upstream-quirks.md](upstream-quirks.md) says the port differs on purpose. GPS coordinates are Earth-centred, millions of metres, so their parsing and conversion round as upstream's do; otherwise `auto` differs by 1e-9 of the scene.

On 41 views, the whole process:

| | Time, upstream | port | Peak memory, upstream | port |
| --- | --- | --- | --- | --- |
| `sfmColorizing` | 10 to 15 s | 4 s | 4.7 to 5.0 GB | 1.9 GB |
| `sfmTransform` | 9.5 s | 4 to 5 s | 2.6 to 2.7 GB | 1.1 to 1.2 GB |

## Eleventh port

The vocabulary tree, in `av-matching/src/voctree.rs`: reading a trained tree, giving each descriptor its word, and finding the images that share most. Upstream's `createVoctree` and the other tools of the tree are not ported.

On 41 views, the number of words every pair of images shares is upstream's, with 500 descriptors per image and with all (`compare_image_matching.py`, which asks upstream's `voctreeQueryUtility`). The pairs themselves differ from upstream's where its bugs did (see [upstream-quirks.md](upstream-quirks.md)). The whole process, with the tree of 512,000 words:

| Descriptors per image | Time, upstream | port | Peak memory, upstream | port |
| --- | --- | --- | --- | --- |
| 500 (Meshroom's) | 0.41 s | 0.08 s | 350 MB | 290 MB |
| All | 2.2 s | 0.5 s | 440 MB | 390 MB |

The tree is read with plain file reads and its centres are laid out eight side by side, which the compiler turns into SIMD without changing a result. Images are compared through a list per word, so that only images that share a word cost anything.

## Track forks

41 Monstree views, upstream's features and matches, the port from `tracksBuilding` to `sfmExpanding`. 2.7% of tracks have two features of one view, but they are long ones, with 8% of all observations. Judged against cameras built without any forked track:

| Feature at a fork | Within 4 (error / scale) | Within 1 |
| --- | --- | --- |
| Joined last (upstream) | 97.7% | 77.6% |
| Most matches (the port) | 99.4% | 87.5% |
| Better of the candidates | 100% | 92.5% |
| For comparison, views of tracks without forks | 99.7% | 90.3% |

Ties in match count (a fifth of forks) are best broken by the lowest feature number.

| Tracks | Landmarks | Observations | RMS px | Cameras from two halves of the tracks: position, degrees |
| --- | --- | --- | --- | --- |
| Joined last (upstream) | 81,009 | 335,548 | 1.91 | 0.027%, 0.033 |
| Most matches | 81,010 | 335,700 | 1.90 | 0.023%, 0.029 |
| View dropped from the track | 80,993 | 332,350 | 1.89 | 0.022%, 0.026 |
| Track dropped (the program's default) | 78,610 | 308,330 | 1.84 | 0.024%, 0.026 |

The port keeps the feature with the most matches. It leaves no view out, and lands almost as close as features of tracks without forks. The cameras of all four lie within 0.011% of the scene's radius and 0.012° of those of the joined-last rule. The last column is a mean of three splits and noisy. The lower RMS of the last two rows comes partly from having fewer observations.

## DepthMap prototype

`av-depthmap` ports upstream's `depthMap` library with kernels written in Rust with [CubeCL](https://github.com/tracel-ai/cubecl) 0.11.4, on its native Metal backend (`metal-native`; its `metal` feature goes through wgpu), which turns fast math off. So far it holds the normal map and all of semi-global matching, from a scene and its images to a depth map. `aliceVision_depthMapEstimation` runs the latter; its maps and their headers are upstream's (`av-mvs/src/maps.rs`), and `depthMapFiltering` and upstream's `meshing` read them.

The normal map:

- On Monstree's six views at an eighth of the resolution, it has normals on the same 515,854 pixels as upstream's CPU build, 99 % within 0.017 degrees. 99 are reversed, all of planes seen edge-on.
- A 504x378 map takes about 2 ms after the kernel's first compilation (170 ms).
- Metal has no `f64`, so the plane fit sums in `f32` around the centre point; upstream's `double` sums and the same change in `f32` agree on the CPU.

The similarity volume of semi-global matching, where the time goes. One Monstree view against five others, 252x189 pixels by 201 depths:

| | per other view |
| --- | --- |
| Upstream's SYCL kernel on the CPU (M4 Pro, 12 cores) | 14 s |
| Upstream's SYCL kernel on the GPU (AdaptiveCpp's Metal backend) | 0.11 s |
| CubeCL on the GPU | 0.06 s |

- 98.1 % of values equal upstream's CPU ones and 99.6 % are within one step of 254; of 8.3 million, a handful differ by more than 10, at most by 31. With consistent scale turned on, checked against upstream's Metal volume, 97.6 % are equal.
- Texels are stored and interpolated in half precision, as upstream does (the `half` crate is CubeCL's type for it). Doing it in `f32` left only 85 % equal and was slower, 0.08 s. Keeping the sampling's products from being fused (below) raised it from 95 % to 98 %. The remaining differences are unexplained.
- 0.4 % are valid on one side only, all on reference pixels lying exactly on the margin to the image's edge.
- The volume is 9.6 MB here; upstream allocates 393 MB for each of its two, sized for the largest tile and depth list.
- Dispatches cover 16 depth planes each, to stay under the system's limit on a GPU command.

What CubeCL asks of a kernel: no `continue` or `return`; a struct can't be copied or assigned as a whole, only field by field; literals in mixed arithmetic need their type (`30.0f32`); there is no `log2`.

The optimisation of that volume, with the same `p1` and `p2` as upstream:

| | time |
| --- | --- |
| Upstream on the CPU | 8.0 s |
| Upstream on the GPU | 0.26 to 0.51 s |
| CubeCL on the GPU | 0.05 s |

- From upstream's similarity volume, every value equals upstream's, on its CPU and its Metal volumes.
- From ours, 65 % of values are equal and 94 % of pixels have their best depth on the same plane: the optimisation carries small differences along its paths. Upstream's CPU and Metal builds differ as much from each other (66 % and 95 %).
- Most of it comes from the reference pixels on the margin, where rounding decides whether there is a value at all. With upstream's values on those alone (a temporary experiment), 98 % of pixels had the same best plane.
- Upstream runs the paths over its 512x512 buffers, five times this volume. We run over the volume; the margin makes the results the same.
- One dispatch per slice finds the cheapest of each column and the cost of a jump, another updates the slice.

The depth map taken from the optimised volume:

- From upstream's optimised volume, the same pixels get a depth, every depth is within 4e-7 of upstream's and every similarity equals it.
- With all three steps ours, 92.2 % of the SfM points seen by the view are within 1 % of their depth, against 92.1 % for upstream's CPU and Metal builds. The maps differ by more than 1 % on 4.3 % of pixels; upstream's two builds do on 3.9 %.
- The three steps take about 0.35 s here, with the kernels' compilation; upstream's take about 1 s on the GPU and 80 s on the CPU.

What comes before the volume, against the same run of upstream (`compare_sgm`):

- The cameras are equal bit for bit, but for three values of one of them, one unit in the last place apart. The same five views are chosen.
- All 201 depths of the list equal upstream's, and so does the range each view is compared at.
- All six image pyramids equal upstream's bit for bit, which also covers the port of OpenImageIO's Lanczos filter that shrinks the images. It runs on the GPU (`downscale.rs`), equal bit for bit to the CPU's `av_image::downscale`; `image`'s `imageops` was tried and left 6 % of the first level's values different (it clips to 0..1, cuts the filter at the borders and sums in two passes).
- With the images read before, the whole of semi-global matching takes 0.95 s, of which 0.6 s is reading, shrinking and halving six images; reading them from the disk when they aren't cached takes about 8 s more. Peak memory is 0.76 GB. Shrinking the images on the CPU took 0.25 s longer and peaked at 0.6 GB. They go to the GPU 16 MB at a time: a whole 195 MB image at once peaked at 1.47 GB. Upstream's depth estimation of one view peaks at 0.6 to 0.7 GB with its Metal build and 1.4 GB on the CPU.

Semi-global matching, against upstream's `_sgm` maps (`compare_depth_maps.py`):

- On Monstree's six views at `--downscale 8`, depths differ by more than 1 % on 2.0 to 4.3 % of pixels, against 3.9 % between upstream's CPU and Metal builds. Header values are upstream's; the `exr` crate adds `type` and `chunkCount`. Upstream's `depthMapFiltering` and `meshing` make 9962 vertices from our maps and 10098 from upstream's.
- The six take 3 s with the images cached (0.9 GB at the peak).
- One 2016x1512 view as one tile (801 depths) takes 22 s and 5.3 GB, nearly all of it in the similarity volume; upstream's Metal build takes 50 s and 4.7 GB on one tile. In its default four tiles it needs 19 s, refinement included.

Images larger than the tile buffer are cut into overlapping tiles (`av-mvs/src/tiles.rs`), each with its own views and, with `--sgmDepthListPerTile`, its own depths, and the tiles' maps are blended across the overlaps. Checked at `--downscale 8` with a 256x256 buffer and a padding of 32, six tiles per view:

- On two views, all 24 tiles (with and without per-tile depth lists) get the views, depth counts and depth ranges that upstream logs.
- Depths differ from upstream's by more than 1 % on 9.0 % and 6.7 % of pixels, against 7.1 % and 4.1 % for one tile with the same step and views. The difference between the two is the optimisation: upstream runs its paths over the whole 64x64 buffer, starts the backward ones at the first slice and swaps the tile's offsets. With all three imitated (a temporary experiment), the figures were 7.1 % and 4.3 %, the same as one tile's.
- Neither way is measurably better: on all six views 78.86 % of the SfM points are within 1 % of their depth, against 78.92 % upstream, and 78.73 % against 78.67 % with per-tile depth lists.
- At the default settings (`--downscale 2`, per-tile depth lists) one 2016x1512 view is six tiles of 165 to 894 depths: semi-global matching alone takes 3.2 s with the images cached (6.4 s with a cold file cache) and 1.3 GB at the peak. 3.0 % of its depths differ by more than 1 % from upstream's Metal build's `_sgm` maps; see below for the whole run, refinement included.

### Refinement

`av-depthmap/src/refine.rs` ports upstream's `Refine`: SGM's depth and thickness map (the thickness smoothed on the CPU) is upscaled to one value per pixel of the refine scale; 31 depths a step apart around each are compared with up to four views into a volume of half-precision sums; a sliding Gaussian window over that, tried 10 times finer than the steps, picks the depth; and 100 iterations pull each depth between the fine depth, SGM's depth and its neighbours', depending on how bent the surface is and how much the image varies. Each iteration reads the last one's depths (upstream's SYCL port updates in place, see `upstream-quirks.md`). The window's weights are a table, as they depend only on the distance in samples; that gives the same values as computing them for every pixel and is 300 times fewer `exp`s. The volume is added to view by view in single precision and stored in half, as upstream does.

Against upstream's CPU build on Monstree's six views at `--downscale 8` (`compare_depth_maps.py --upstream tmp/compare_depth/mini6/sgm_cpu`):

- The upscaled depths and the sizes of the steps agree wherever SGM's depths do: on the first view, on no pixel where they are equal does a step differ by more than 1 %.
- The refined and fused depths differ by more than 1 % on 1.3 to 3.8 % of pixels (SGM's: 2.0 to 4.3 %), and 17 to 43 % of them are the same to the last digit. On 158,860 of the first view's pixels both agree to 5 digits, which is where the optimisation was compared.
- After one iteration the optimised depths are mostly those of upstream's, the same clamped step; the similarities are not, as the energies reach nearly 90 degrees and depend on whether the neighbours have moved. After 100 iterations 4.4 to 7.7 % of depths differ by more than 1 %.
- Neither is measurably better against the SfM points: 87.76 % within 1 % for both, 73.6 % against 74.0 % within 0.3 % (final), 88.6 % and 75.9 % for both before the optimisation. With tiles of 256x256 and a padding of 32: 86.2 % against 86.4 %, 88.9 % against 88.6 %.
- `--refineInterpolateMiddleDepth` was checked on the upscaled maps (without refining): depths differ by more than 1 % on 7.3 % of pixels, steps on 2.4 %.
- The six views take 4.1 s with the images cached (0.78 GB resident at the peak); upstream's CPU build takes 82 to 133 s for one. At the default settings one 2016x1512 view takes 6.1 s, of which semi-global matching is 3.2 s, with a peak memory footprint of 1.34 GB; upstream's Metal build takes 13.9 s and 3.26 GB (1.09 GB against 1.19 GB resident).

### Filtering

`aliceVision_depthMapFiltering` (`av-mvs/src/filter.rs`, `programs/depth_map_filtering.rs`) ports `Fuser::filterGroups` and `filterDepthMaps` on the CPU: each depth of the ten nearest views is placed in 3D and projected into the view, and the views whose depth lands within `pixToleranceFactor` pixel sizes of the view's own count; the count (`_nmodMap.png`) then decides which depths stay and which weak similarities become strong. `Cameras::load_depth_maps` takes the cameras from the maps' headers (`AliceVision:downscale`, `P`); `--computeNormalMaps` runs the GPU normal map kernel on the result.

- Upstream does not clear its counts between views (`upstream-quirks.md`). With that put back for a test, the port's depth, similarity and count maps are equal to upstream's on Monstree's six views except for 0.5 % of one view's counts. The same holds with `--pixSizeBall 1 --pixSizeBallWithLowSimilarity 2 --minNumOfConsistentCams 4 --rangeStart 1 --rangeSize 2`; the normal maps of that run are those of the kernel, which equals upstream's on upstream's own depths.
- It takes 0.13 s with warm caches (40 MB resident) for the six views, against 2.9 s (136 MB) for upstream's.

`python3 -I baseline/compare_depth_filtering.py <port folder> <upstream folder>` compares the two folders' depth, similarity and count maps and headers.


### GPU backends

`av_depthmap::client(Backend)` picks the runtime: `Auto` takes the first of CUDA, ROCm, Metal and Vulkan that has a device (CubeCL's `Device::cuda(0)` and so on say "not linked" or "no such device" without a driver, which is how a machine with another vendor's GPU falls through to Vulkan). `--backend` of `depthMapEstimation` and `depthMapFiltering` sets it, by name or as upstream's 0 (CUDA) and 1 (here: auto). A runtime the build does not link is an error that names the Cargo feature.

Linux and Windows always link Vulkan (the portable runtime, pure Rust through wgpu, so it cross-compiles); macOS always links `metal-native`. `--features vulkan` adds Vulkan on macOS, through KosmicKrisp. `--features cuda,rocm` add the vendors' runtimes on Linux and Windows: they bring a bundled LLVM that CubeCL's build script downloads for the building machine, so they do not cross-compile. `av-gpu` carries the features, since a feature cannot depend on the target.

#### Several GPUs, and which

`--backend` takes one or more values (`--backend rocm vulkan:Arc`, or the option repeated); each is a runtime, or a runtime and its devices (`runtime:device,device`). A device is its PCI address (`0000:03:00.0`, the same through every runtime and kept over restarts: CubeCL reads it from CUDA, HIP and Vulkan's `VK_EXT_pci_bus_info`), the index its runtime lists it at, or a part of its name (case-insensitive). The start of a run logs every GPU it uses with these, and a device that matches nothing is an error that lists what the runtime has. A runtime alone means all its devices, except that Vulkan leaves out integrated GPUs and software rasterizers where there is a discrete GPU. `auto` (the default) is every runtime the build links, CUDA, ROCm, Metal, then Vulkan, so an AMD GPU can run on ROCm while an Intel one runs on Vulkan. `--nbGPUs` (0 is all) cuts the list. 0 is CUDA and 1 is auto, as upstream's numbers.

A card is used once. Each device reports who it is (`DeviceIdentity` in CubeCL): PCI address (Linux), adapter LUID (Windows), registry id (macOS). Two devices with such a key in common are the same card if the keys are equal. Where they have none in common, the same name has to do. That is what KosmicKrisp and Metal need: on this Mac KosmicKrisp reports no key (only the vendor), Metal only the registry id, and both say `Apple M4 Pro`. So `--backend metal vulkan` and `auto` use the one GPU once and log "Used once: Apple M4 Pro (vulkan 0) is the same card as Apple M4 Pro (metal 0)". The first runtime to name a card keeps it. Two identical cards without any key, one runtime linking more of them than another, would lose one: not seen.

The devices are used by `on_gpus` in `programs/mod.rs`, one thread each. Upstream gives each device one contiguous share of the views, fixed in advance; here a thread takes a run of neighbouring views (a quarter of its fair share) and then the next run, so that a slower GPU is not waited for, and the views it takes still share their images. Each thread keeps its own pyramids, so a view's neighbours are uploaded once per GPU. The first error stops the others after their current view. With different GPUs, which one computes a view changes from run to run, and so do the values a little (see the Vulkan notes below on half precision). In `depthMapFiltering` only `--computeNormalMaps` uses the GPUs; upstream has no `--nbGPUs` there and uses all, which is the default here too.

On the one-GPU Mac, three workers sharing the Metal device gave the same maps as one worker, in 5.9 s against 3.8 s and with 1.9 GB against 0.84 GB: the threads work, but a device does not speed up for a second thread, as expected.

`cargo run --release -p av-depthmap --example gpu_devices` lists the devices as `--backend` can name them.

#### Vulkan on the Mac (KosmicKrisp)

Run on an M4 Pro with the LunarG SDK 1.4.370.0 (KosmicKrisp, Vulkan 1.4 on Metal 4; MoltenVK is deprecated). Build with `VULKAN_SDK=~/VulkanSDK/1.4.370.0/macOS cargo build --release -p alicevision --features vulkan`; run with `DYLD_FALLBACK_LIBRARY_PATH=/usr/local/lib` (the loader the SDK installer puts there; macOS drops `DYLD_*` variables when a program starts through `/bin/bash` or `/bin/sh`, so a script or a Meshroom node that launches the program does not pass it on, and the run then finds no Vulkan device) and `VK_DRIVER_FILES=$VULKAN_SDK/share/vulkan/icd.d/libkosmickrisp_icd.json` so that MoltenVK is not taken. `cargo run -p av-depthmap --example gpu_devices` lists what each backend finds. Tests run on another backend with `AV_TEST_BACKEND=vulkan cargo test -p av-depthmap`.

- The first run failed in wgpu's validation: a dispatch of 72,559 cubes along one dimension, where Vulkan allows 65,535 (CUDA and Metal allow far more). The one-dimensional kernel (`fill_kernel`) now spreads its cubes over two dimensions when needed and reads `ABSOLUTE_POS`. The other launches are two- or three-dimensional and small.
- The six views of the Monstree mini set at downscale 8: 3.4 s and 1.10 GB through Vulkan, 3.8 s and 0.84 GB through Metal (warm). Metal gives the same values on every run.
- The depth maps are of the same quality (against the SfM points of a view: depth/distance median 0.99995 for both, 96.6 % against 96.5 % within 1 %), but not equal value for value: about half the values differ and about a fifth by more than 1e-3, because SGM's argmin turns small differences into other plateaus. The pyramid's levels differ from the CPU filter by up to 0.5 on the 0..255 scale, where Metal's are bit for bit equal. The pyramid test allows 1.0 on a runtime other than Metal; the other nine tests pass exactly.
- The cause is not known. CubeCL does not turn fast math on for Vulkan, as I first thought: `supports_fp_fast_math` is set when the device has `shaderFloatControls2` (KosmicKrisp has), but neither CubeCL's SPIR-V compiler (0.11.4 and 0.12.0-pre.3) nor the `#[cube(fast_math = ..)]` attribute produces any fast-math flag or `NoContraction` decoration for it. So the half-precision differences come from KosmicKrisp's own compilation of the SPIR-V (Apple's compiler fuses and reorders unless told not to, which `metal-native` does explicitly), or from an operation CubeCL lowers differently. Finding out needs a kernel-by-kernel comparison; not done.

### CubeCL on Metal

Three things changed results without any error, and are worked around:

- CubeCL fuses every `a * b + c` into an `fma` in its own optimisation pass, whatever the math mode, and has no switch for it. Upstream's CPU build fuses single-precision math as its compiler sees fit, but rounds every half-precision operation. A product that must stay one is computed through `f32` casts (`product` in `pyramid.rs`), which rounds the same.
- A half-precision division by a constant is not rounded correctly: one in six results was one step low. A divisor that comes in at runtime is exact, as are single-precision divisions.
- Looking up two pyramid levels with two loops in one kernel gave the second a wrong offset, although the generated Metal reads correctly; presumably Apple's compiler. The second is now taken as one step from the first.

`#[comptime]` fixes a value when the kernel is compiled. It pays where it lets the kernel skip work: sampling one level instead of two made the similarity volume a quarter faster (a runtime branch did as well). Unrolling its patch loops made it up to twice slower and its compilation take 9 s. For the pyramid's filter, comptime weights and unrolling made no measurable difference to a 4032x3024 image's 4 to 6 ms; the weights stay comptime so that they are the host's, bit for bit.

The reference is upstream's SYCL backend on the CPU (`baseline/build_sycl.sh omp`). Its Metal build computed wrong depth maps until a misplaced parenthesis in upstream's path averaging was patched (`0007`).

```sh
cargo run --release -p av-depthmap --example compare_normals -- <folder of upstream depth and normal maps>
cargo run --release -p av-depthmap --example compare_volume -- <folder written with ALICEVISION_SGM_DUMP>
cargo run --release -p av-depthmap --example compare_pyramid -- <dense image> <dumped .mipmap> <downscale>
cargo run --release -p av-depthmap --example compare_sgm -- <scene> <images folder> <dump folder> <view id>
python3 -I baseline/compare_depth_maps.py   # the program against upstream's, pixels and headers
```

## Meshing

`aliceVision_meshing` (`programs/meshing.rs`, the `av-mesh` modules `point_cloud`, `tetra`, `graph_cut`, `maxflow`, `mesher`, `clean`, `space`, `hexahedron`, `march`) ports `Fuser`, `PointCloud`, `DelaunayGraphCut` and `MeshClean`: the bounding box comes from the SfM landmarks (`space.rs`) or `--boundingBox`; the depth maps' pixels are fused into a point cloud with their views (`point_cloud.rs`); a Delaunay triangulation of it (`axiolid-tetrahedralize`, wrapped in `tetra.rs` with the infinite cells emulated) gets a weight per cell and facet by marching rays from each point to its views (`graph_cut.rs`, `march.rs`); a Boykov-Kolmogorov max-flow (`maxflow.rs`, own code, safe) labels cells full or empty; the surface between them is cleaned of bubbles, small groups, bad solid angles and large helper-point triangles (`mesher.rs`) and of non-manifold vertices (`clean.rs`). The kd-tree is `kiddo`. Float sums over cells are atomic (a compare-and-swap on the bits), so there is no `unsafe`.

- With `--seed 1` the port's runs equal each other bit for bit; upstream's differ from each other (`upstream-quirks.md`).
- On Monstree's six views (upstream's filtered depth maps, `--seed 1`): 41 463 points after the pixel size filter (upstream's three runs: 40 790 to 41 013), 37 418 to 37 629 mesh vertices (upstream 37 077 to 37 303), 74.7k to 75.1k triangles (74.0k to 74.4k), area 6.04 to 6.15 (6.03 to 6.10), the same bounding box. Vertices lie 2.4 mm from upstream's in the median (0.7 mm between two runs of upstream), 4.9 mm at 90 %.
- It takes 1.7 to 2.6 s with 172 MB resident, against upstream's 5.1 s and 1.30 GB. The memory is mostly upstream's full-size arrays of points and kd-tree entries over every pixel; the port keeps the valid points of each view.
- `python3 -I baseline/compare_meshing.py <A.obj> <B.obj>` compares two meshes: counts, area, bounding box and nearest-vertex distances.

## Intrinsics transforming

`aliceVision_intrinsicsTransforming` (`programs/intrinsics_transforming.rs`) replaces every camera with an ideal pinhole (the focal length and principal point kept, `--scaleFactor` applied, a camera that is not a pinhole given `--fakeFov`) or an equirectangular one, and moves the landmarks' observations and the tracks to where the new camera sees the same ray. It is the step before `exportImages` in Meshroom's photogrammetry graph. On Monstree's six views, with and without `--scaleFactor 0.5 --correctPrincipalPoint true` and with `--type equirectangular`, the output scene equals upstream's to the last digit upstream writes. `python3 -I baseline/compare_intrinsics.py <upstream .sfm> <port .sfm>` compares two outputs.

## Export images

`aliceVision_exportImages` (`programs/export_images.rs`) reads each photo as linear RGBA (`av-image/src/rgba.rs`, the same colour conversion as upstream's), resamples it to the target camera and writes an EXR. The resampling is per output pixel `source.project(target.backProject(pixel))` with a bilinear sampler, or the mean of the covered source pixels where the map shrinks the image in both directions (`av-image/src/remap.rs`, computed in bands of 32 rows so no full map is held); a target that differs only in its distortion takes upstream's shorter path. On Monstree's six views the pixels are bit-identical to upstream's for the default target, a `--scaleFactor 0.5` target with `--exportFullROD true --evCorrection true` (windows and headers equal, apart from `colorInteropID`), and the output scene equals upstream's up to the digits printed.

The writer (`av-image/src/write.rs`) makes and compresses the scan lines on the program's own rayon threads, from the float pixels, with no planar copy: the library's own parallel writer prepares lines on one thread. Images run side by side, at most `max(2, threads / 4)` at a time and as memory allows: 3 at a time were as fast as 6 and held half the memory (1.5 GB instead of 3.3 GB). Upstream takes 3.7 s and 1.1 GB for six 12-megapixel views with the output on an internal SSD; the port 1.35 s. On the external drive, which writes 30 MB/s, both programs take 11–12 s: the 290 MB of output is the limit.

## Mesh filtering

`aliceVision_meshFiltering` (`programs/mesh_filtering.rs`, `av-mesh/src/filtering.rs`) is AliceVision's own code (`Mesh`, `MeshClean`, `MeshAnalyze`, `MeshEnergyOpt`), not the vendored MeshSDFilter, which only `meshDenoising` uses. The OBJ is read as Assimp reads it: its own float parser (integer and fraction rounded to single precision one after the other), points joined where equal and numbered by first use, triangles with a point twice dropped. Then the triangles the filters choose are removed, the points that make the surface a non-manifold are split (`Cleaner`, as meshing does), and the surface is smoothed by Laplacian steps (each point moves by `lambda` times the bi-Laplacian step, within the box of the original points). On Monstree's meshing output (37 020 points, 73 992 triangles) the default run gives the same triangles as upstream's and the points the same but for 44 that differ by one step of single precision; subsets, ratio and large-triangle filters give the same triangles. It takes 0.1 s and 40 MB against upstream's 0.35 s and 118 MB. `python3 -I baseline/compare_mesh_filtering.py <upstream .obj> <port .obj>` compares two outputs. `Mesh::write_obj` now numbers points by first use as Assimp's exporter does.

## Texturing

`aliceVision_texturing` is the last step of Meshroom's photogrammetry graph. Input: the dense point cloud scene (landmarks with observations), the filtered mesh, and the folder of `exportImages` EXRs (their `AliceVision:EVComp` is read for `--correctEV`). Output: `texturedMesh.obj` + `.mtl` and one texture per atlas (UDIM names `texture_1001.exr`, ...).

Scope of the first port (decided): the template path. Colour textures, OBJ + MTL, UDIM, subdivision, PullPush visibility remapping, the Basic unwrap, multi-band blending, padding, `--fillHoles`, EV correction. Not ported, failing with "not ported yet": normal, height and displacement maps (`--inputRefMesh`, `--normalsFolder`), mesh output other than OBJ, LSCM and ABF unwrapping.

Steps, each checked against upstream on Monstree's six views before the next:

1. **Textured mesh**: `Mesh` gains UV coordinates, triangle UV ids and material ids; the OBJ reader takes `vt`, `usemtl`, `mtllib`; the writer makes OBJ + MTL as Assimp's exporter does.
2. **Visibility**: reference points and their views from the dense scene; pull from the nearest reference point (kiddo); push to the nearest triangle (own BVH, tested against brute force); the union as PullPush.
3. **Subdivision** towards `--subdivisionTargetRatio` (default 0.8) of the reference density, by edge midpoints, with the four nearest reference points as the local edge length.
4. **Basic unwrap** (`UVAtlas`): one chart per triangle, merged along edges with a camera in common, packed by rectangle into atlases. Deterministic, so the UV coordinates should equal upstream's.
5. **Texture generation**: per triangle the best cameras by projected area and vertex support, assigned to frequency bands; per camera a Laplacian pyramid (Gaussian downscale by `--multiBandDownscale`, via `av_image::resize::Taps` with a Gaussian kernel, OpenImageIO's arithmetic); rasterised into per-band accumulators. Upstream's loop over triangles writes shared border texels from several threads; the port splits the texture into bands of rows so no two threads write the same texel, and processes atlases in chunks as memory allows (an 8192-pixel atlas with 4 bands is 4 GB of accumulators).
6. **Output**: edge padding or hole filling, optional downscale, working to output colour space (OCIO), EXR (half) / PNG / JPEG / TIFF through the existing writers.
7. **Program**: the options of upstream's `main_texturing.cpp`, Meshroom's node names.

### Laser scans

Meshroom's template `lidarMeshing` is ported: `importE57` reads the scans (`av-ingest/src/scans.rs`), thins them out and divides the space into regions of at most `--maxPointsPerBlock` points (`av-fusecut/src/scans.rs`); `lidarMeshing` makes a mesh of each region as `meshing` does from landmarks, with the scanner's places as cameras; `lidarDecimating` leaves out points as long as the surface stays within `--errorLimit`; `lidarMerging` puts the regions together. The regions are listed in a JSON file, which is upstream's.

`cargo test --release -p alicevision --test laser_scans` scans a made-up room from two places: each wall of the mesh has 97 to 103 % of its area. With `-- --ignored` it runs the template through Meshroom's engine. Two scans of [libE57's examples](http://www.libe57.org/data.html), at 1 cm: `pump` (5 places, 1.2 million valid points) takes 7 s, `manitou` (5 places, 1.1 million) 32 s. `Trimble_StSulpice-Cloud-50mm` (5 places, 8.5 million, no rows and columns), at 5 cm in 25 regions, takes 4 minutes, 9 s of them for the import.

`cargo run --release -p alicevision --example phone_scan -- <recording> <output.e57>` turns a recording of the iPhone app Stray Scanner into scans, one for every 15th frame, whose intensity is the confidence (`--minIntensity 0.9` takes only the best). The mesh of a living room recorded for 96 s is recognisable but rough: the phone's own positions drift, and depths measured more than 600 frames apart differ by 6 cm in the middle case.

LSCM and ABF unwrapping come from Geogram upstream. Different (valid) UVs from a pure-Rust crate are accepted: `uvunwrap` (0.3.0) was benchmarked against `foil` on Monstree's mesh and chosen (faster, fuller atlas, less stretch). It does both LSCM and ABF; `av-mesh/src/unwrap.rs` converts its pages to atlases and flips v to the OBJ convention.

Status: steps 1 to 7 are done. On Monstree's six views with Pull remapping the port's meshes have the same triangles as upstream's and the same texture coordinates (but for six triangles); the textures differ by less than 1e-3 on all but 0.04 % of the values. The default PullPush run takes 13 s against upstream's 26 s. `--fillHoles` is OpenImageIO's push-pull (`av_image::fill_holes`, triangle filter, now in `av_image::resize_with`); textures are written as exr, png or jpg.

## Panorama

The eight programs of Meshroom's panorama templates. `av-panorama` has what is about images: the fisheye circle, Papywizard's files, warping, seams, blending, assembling and finishing. `av-sfm` has the rotations: `rotation_averaging.rs`, `panorama.rs` and, in the bundle adjustment, 2D constraints.

Images stay on disk and are read when a part needs them; merging and post-processing read and write a few rows at a time (`av-image/src/strips.rs`), as a panorama can be larger than the memory.

`plugins/alicevision/tests/panorama.rs` photographs a made-up world and computes both templates through Meshroom's engine (`cargo test --release -p alicevision --test panorama -- --ignored`, about two minutes). With 48 photos of 1200×800, the 16 cameras are within 0.002° of the true ones and 99.7 % of the panorama within 5 % of the world's brightness; with 18 fisheye photos the 6 cameras are within 0.005°.

`baseline/compare_panorama.py` compares the filling around images, the distances, the first labels, the graph cut and the whole of upstream's `processImage` for its three ways of blending, on three scenes: every number is the same. `baseline/compare_rotation_averaging.py` compares `L2_minimization`: the same to 5e-8 radians when both go on until nothing moves. For what is not compared, see [gaps.md](gaps.md).

USD files hold a prim for each 2D constraint, tens of thousands in a panorama. `openusd` looks through all children of the parent for each new one, which took 170 s for 67,000; `av-sfmdata/src/usd/write.rs` authors each in a layer of its own and tells the parent once, in 2.5 s, with the same file as the result.

## Camera tracking

`keyframeSelection`, `applyCalibration`, `sfmTransfer`, `sfmTriangulation`, `convertDistortion`, `exportDistortion` and `meshDecimate` complete Meshroom's template for camera tracking without a calibration, with `sfmExpanding --useTemporalConstraint` and the plugin for [previews](plugins.md#scene-preview). `checkerboardDetection` and `distortionCalibration`, ported from the release 3.4.0, add the one with a calibration.

- `av-video` reads videos. `Video` knows the time of every frame, which AVFoundation lists without decoding, so frames are found by their number even if they are not evenly spaced. Each thread decodes a part of its own with `Frames`. The frames come upright and with the colors of ordinary images; those of HDR and wide-gamut videos are converted, on macOS by the system.
- On Windows, `av-video` loads Media Foundation at run time, as the N editions lack it. It asks for the decoder's own pixels (NV12 or P010) and makes the image itself (`yuv.rs`), so that the result does not depend on Windows' video processing. How HDR is made darker was measured on macOS. The turn, colors, camera and lens come from the file's header (`quicktime.rs`).
- On Linux, `av-video` has GStreamer list the times of the stored samples, then decode (`gstreamer.rs`), in software where possible, so that all computers give the same. The image is made as on Windows. Some files do not store the times of all frames, such as AVI with frames out of order; there the decoded frames are counted, always from the first one. On Windows, GStreamer reads what Media Foundation cannot, if Meshroom downloaded it (`fallback.rs`): `ALICEVISION_GSTREAMER` names its folder, and `ALICEVISION_VIDEO_DECODER=gstreamer` leaves Media Foundation out. Waiting for GStreamer ends with an error after a minute without progress. The test `frames_are_those_of_macos` compares it with AVFoundation on a Mac that has GStreamer's official package; it is ignored by default.
- `av-ingest` has the keyframes (`keyframes.rs`) and the optical flow they are chosen by (`flow.rs`). Given the same shrunk images, the scores equal OpenCV's in all six digits that are written.
- `av-sfm/src/smoothness.rs` smooths the camera's path: a cost on the differences of consecutive poses in the bundle adjustment, and poses for frames that have none.
- `av-calibration/src/checkerboard` finds checkerboards: corners at several sizes of the image, boards grown from them, then boards merged and nested ones joined. `av-calibration/src/lens` finds a lens's distortion from them: first what makes the boards' lines straight, in steps that free more and more parameters, then, for anamorphic lenses, the squeeze that makes them views of a flat board, with errors measured before the squeeze, or a small one would fit anything. The derivatives by the models' parameters are in `av-camera/src/undistort_parameters.rs`.
- `av-sfm` also has `calibration.rs`, `transfer.rs` and `undistortion.rs`, `av-mesh` has `decimate.rs`.

`plugins/alicevision/tests/camera_tracking.rs` films a made-up wall, in front of which a masked ball moves, and computes the template through Meshroom's engine (`cargo test --release -p alicevision --test camera_tracking -- --ignored`, four and a half minutes, needs a GPU). All 48 cameras are within 0.0023 of where they were, at a distance of 4, and the middle of the simplified mesh within 0.04 of the wall. A second test films it through a lens that distorts and gives the template with a calibration four pictures of a checkerboard (six minutes): the lens is found to 0.03 pixels, the cameras to 0.0025. A third computes only the template `distortionCalibration`, in seconds. Masks it makes itself stand in for the segmentation, and images are matched without the vocabulary tree.

### Depths

`depthmapTracksInjecting`, `sfmBootstrapping --method depth` and the depths in `sfmExpanding` complete Meshroom's template for camera tracking with depth. They help where a camera hardly moves, so that nothing can be triangulated.

- **The start** (`av-sfm/src/bootstrap.rs`): the points one image has at its depths are looked for in the images it is paired with, each of which gets its pose from them. The image whose points fit the others best is taken, with the one that fits it best.
- **Growing** (`triangulation.rs`): a track that cannot be triangulated gets its point from one of its depths, that which most of its images agree with. `--ignoreMultiviewOnPrior` does so for all tracks. The bundle adjustment holds the points near their depths (`bundle.rs`), so the scene is in the depths' units, usually meters.

Tried on a film with the depths of `DepthAnything3`, 8 frames at a time, against the cameras found from all 112: where the camera moved by 0.1 and 0.4 % of the distance to the scene, `--method classic` found no pair to start from, and with depths all 8 frames got a camera, though with movements that small the path is only roughly right: its cameras are typically 7 to 26 % of the path's own extent off. At 9.5 % both ways work and are 1 to 2 % off. On two sets of ordinary photos the cameras with and without depths are 0.1 to 0.3 % of the scene's extent apart.

A test in `camera_tracking.rs` computes the template on the film of the wall, if the plugin and its model are there (`the_template_with_depths_follows_the_camera`, five minutes). All 48 cameras are within 0.011 of where they were, at a distance of 4. Without depths it is 0.0023: where the camera moves enough, depths estimated by a network make the result a little worse.

### A camera that only turns

`nodalSfM` completes Meshroom's two templates for nodal camera tracking. Without translation there is nothing to triangulate, so points are directions, at a distance of 1 from a camera that stays at the origin (`av-sfm/src/nodal.rs`). It starts from the pair with the best score, finds one view after the other from the directions known so far, the one that sees the most first, and adds what each view sees. Then the bundle adjustment refines rotations, camera and directions until no outlier is left. The robust rotation is that of the panoramas, the adjustment that of `sfmExpanding` with the camera's position held.

The templates also needed `exportImages` to write JPEG (`write_rgba` in `av-image/src/write.rs`, with PNG and TIFF), and the preview plugin to draw the landmarks of a scene given as its model.

Two tests in `camera_tracking.rs` film something far away with a camera that turns by 86 degrees, past which a masked ball moves (`cargo test --release -p alicevision --test camera_tracking -- --ignored nodal`, a minute for both). All 24 cameras are within 0.001 degrees of where they were relative to the first, 0.007 through a lens that distorts and is calibrated, and the focal length is right to 0.02 pixels of 875. `nodalSfM` itself takes 1.7 s there, for 41,000 landmarks.

### A scan of the place

`sfmPoseInjecting`, `sfmSurveyInjecting`, `sfmSplitReconstructed`, `maskProcessing`, `maskEroding`, `sfmBootstrapping --method mesh` and `mesh_single`, and `sfmExpanding --meshFilename` complete Meshroom's template for camera tracking with LiDAR, together with the segmentation plugin's `VideoSegmentationSam3` ([plugins.md](plugins.md)). One frame's pose in the scan is given; the others follow from it, in the scan's place and size.

- **Points on the mesh** (`av-sfm/src/triangulation.rs`): a track that cannot be triangulated gets its point where the ray of one of its views meets the mesh (`av_mesh::RayMesh`), that which most of its images agree with. `--ignoreMultiviewOnPrior` does so for all tracks. In the bundle adjustment (`bundle.rs`) such a point is a direction from that view, so it stays on the mesh while the view moves.
- **Survey points**, known places marked in images, are held by residuals of their own.

`plugins/alicevision/tests/lidar_tracking.rs` films a made-up wall and computes the template through Meshroom's engine, with the wall as the scan and the pose of one frame (`cargo test --release -p alicevision --test lidar_tracking -- --ignored`, two and a half minutes). All 24 cameras are within 0.0008 of where they were, at a distance of 4, and within 0.021 after the template's last step, which smooths the path.

Tried on an iPhone 12 Pro's recording: 200 frames of a room, every fifth used, against a mesh of the depths of the same frames, and compared with the phone's own positions. These are not exact either: its depths agree to 2 cm over such a stretch. Where the camera moved by 0.5 m, with the known pose and the lens held (`sfmPoseInjecting --lockPoses`, `sfmExpanding --lockAllIntrinsics`) all 40 cameras are found, typically 1.9 cm off and at most 4.5. With both free, as in the template, it is 15 cm: so short a path says too little about the lens. In another stretch only 5 of 40 cameras were found with the phone's focal length held, as the distortion was held at zero with it; with the lens free all were, typically 5.5 cm off. So lock the pose, and calibrate the lens before if the camera moves little.

## Color calibration

`colorCheckerDetection` and `colorCheckerCorrection` complete Meshroom's template for the colors. `av-calibration/src/color_checker` finds charts as OpenCV's module `mcc` does: patches are areas darker or lighter than what is around them (`prepare.rs`, `contours.rs`), groups of them get a grid, and the colors say which way up the chart is and whether it is one (`search.rs`). The correction is OpenCV's too: a gain, one for each channel, or a matrix that makes the patches' differences in CIE L\*a\*b\* smallest (`correct.rs`).

`baseline/compare_color_checkers.py` compares both with OpenCV on 24 made-up pictures with 28 charts. The outlines are usually 7.7 % of a patch off the true ones (OpenCV's 8.4 %); what is measured is the middle half of each patch. Corrections for 40 made-up cameras are the same to 1.4e-12. On OpenCV's own test photo of a classic chart, the corners are within 2 pixels of OpenCV's; its pictures of the Digital SG and the Vinyl chart are found, too.

`plugins/alicevision/tests/color_checkers.rs` computes the template through Meshroom's engine (`cargo test --release -p alicevision --test color_checkers -- --ignored`, seconds): a second photo under the same light gets its true colors back.

## Objects from two sides

`tracksMerging`, `sfmMerge` and `sfmTriangulating` complete Meshroom's template for an object that is turned over between two sets of photos. Joining tracks is in `av-matching/src/tracks.rs`, scenes in `av-sfm/src/merge.rs`; the similarity between two scenes and the triangulation were there already, for `sfmTransform` and `sfmExpanding`.

`plugins/alicevision/tests/two_sides.rs` photographs a made-up pebble on a table from both sides and computes the template through Meshroom's engine, up to the textured mesh (`cargo test --release -p alicevision --test two_sides -- --ignored`, a minute and a half, needs a GPU). Masks it makes itself stand in for the segmentation, and all images are matched with each other instead of by vocabulary tree. All 46 cameras are within 0.007 of where they were, at a distance of 4.5, and the mesh covers the whole pebble, with every vertex within 0.02 of its surface. Joining tracks passes the cases of upstream's own unit test; the programs were not compared with upstream's by running them.
