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
| `av-sfm` | sfm, calibration | matching and below |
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
| VLFeat SIFT | ported to Rust |
| Eigen | `nalgebra`; `faer` may be looked at later |
| Boost.ProgramOptions | `clap`. Compatible with upstream's syntax, with improvements such as better help. |
| USD | `openusd` (pure Rust); upstream reads what it writes, and the reverse |
| Assimp, for PLY point clouds | `ply-rs-bw` |
| OpenImageIO, for image sizes | `imagesize`, the same as upstream on JPEG, PNG and TIFF. Decoding pixels is not decided. |
| OpenImageIO, for metadata | `kamadak-exif` for EXIF, `exr` for EXR headers; the JFIF and PNG resolution fields are read by hand |
| Camera RAW | later, with its own decoder; `cameraInit` refuses RAW files until then |
| Expat, for lens correction profiles | later; `cameraInit` refuses `--lensCorrectionProfileInfo` until then |
| `std::hash`, for IDs | `xxhash-rust` (XXH64) |
| Boost.Log | `tracing` with `tracing-subscriber` |
| Boost.JSON, PropertyTree | `serde_json` |
| `std::regex` | `regex` |
| Exceptions | `thiserror` in the libraries, `anyhow` in the programs |
| Alembic | deferred. Later: compile it from source (it needs Imath, also compiled; HDF5 is not needed) and reach it through a C++ bridge crate or a small C API covering what AliceVision uses. |

The rest of this section lists candidates.

### Straightforward

| Upstream | Crate |
| --- | --- |
| Boost.Graph, LEMON | `petgraph` |
| TBB, OpenMP | `rayon` |
| nanoflann | `kiddo` |
| E57Format | `e57` |
| Expat | `roxmltree`, `quick-xml` |

### To discuss: the choice changes the numbers or the files

| Upstream | Options | Concern |
| --- | --- | --- |
| Ceres | `ceres-solver` (bindings), or `apex-solver` / `tiny-solver` (Rust) | A different solver gives different bundle adjustment results. |
| Geogram (3D Delaunay) | C++ shim, or a Rust crate such as `axiolid-tetrahedralize` (two months old) | A different tetrahedralisation gives a different mesh. |
| Clp / Osi | `highs`, `clarabel`, `good_lp` | Another solver can return another optimum. |
| FLANN | bind it (it has a C API), or `hnsw_rs` | Approximate search: matches would differ. |
| OpenImageIO | `image`, `exr`, `tiff`, or a C++ shim | No C API. Resampling and colour handling would differ. |
| LibRaw | bind its C API, or `rawler` | Raw development differs a lot between decoders. |
| OpenColorIO | C++ shim, or `opencolorio-rs` | The Rust port is six weeks old with almost no users. |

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

- **Arguments.** Meshroom passes `--name value`. Strings are quoted, booleans are `True` or `False`, and lists are either several space-separated values or one joined string. Upstream parses with Boost.ProgramOptions defaults, which also accept `1`/`0` and abbreviated option names, and it has no `--help`.
- **`clap` is enough for these.** Tried on `clap` 4: `infer_long_args`, `allow_negative_numbers` and a custom boolean parser cover the forms above. It doesn't recognise negative numbers with an exponent (`-1e-05`, as Python prints small values), so those must be rewritten without one before parsing. `allow_hyphen_values` is no substitute: list options then swallow the options after them.
- **Pipeline.** `photogrammetry.mgt` runs TracksBuilding, RelativePoseEstimating, SfMBootStrapping and SfMExpanding rather than `incrementalSfM`, and passes its own node defaults. Ports after the first should follow that chain, and `baseline/reference.sh` will need a variant that does.
- **Python.** Many node files import `pyalicevision` at the top, mostly only `parallelization`, which is pure Python (`src/aliceVision/python/parallelization.py`). Real bindings are used inside `LdrToHdr*`, `SfMFilter`, `SfMChecking`, `SfMPoseFlattening`, `SfMRigApplying`, `IntrinsicsEditing` and `ExtractMetadata`; of these, the shipped templates use `LdrToHdr*` and `SfMFilter`. The baseline has no bindings (SWIG is off).

## Matching upstream's numbers

- **Test each program on the baseline's inputs**, so that differences don't add up across stages.
- **Compare in two tiers:** math we port within tolerances; where a crate replaces a C++ library, by quality (cameras reconstructed, reprojection error).
- **Bit equality is not realistic.** AppleClang fuses multiply-add on arm64 and Rust doesn't. We need tolerances per algorithm.
- **Random sampling can match.** Seeds default to a fixed value, and `mt19937` is fully specified. `std::uniform_int_distribution` and `std::shuffle` are not, so we would port libc++'s versions.
- **IDs.** Upstream builds view, intrinsic, rig and image group IDs with `std::hash`, which differs between platforms. The port's are XXH64 over an encoding of its own (`av_core::IdHasher`), so comparisons match views by image path and intrinsics by content.

## Upstream behaviour the port changes

Found while reading `convertSfMFormat`:

- **Relative folders.** `featuresFolders` and `matchesFolders` are written relative to the input file, even when the output is in another directory. The port makes them relative to the output.
- **Ancestors.** `convertSfMFormat` drops them even with every part enabled, because it never passes the `ANCESTORS` flag.
- **Camera centres.** Upstream stores rotation and translation and recomputes the centre when saving, which moves it by about 1e-14 (relative). The port keeps the centre as read.
- **Dots in metadata keys.** Upstream writes such a key as nested objects and reads it back as an empty value. The port writes it as it is, and joins nested ones again.
- **Unreadable output.** With `--observations false`, upstream writes a `.sfm` file that it cannot read. The port writes an empty entry, which both can read.
- **White list.** The port keeps a removed view's pose if a kept view uses it, and drops landmark references to removed views.

In the USD format:

- **Rig views.** Upstream does not store whether a rig view's pose is independent, and reads every view back as independent. The port adds `av:isPoseIndependant`, which upstream ignores.
- **Distortion initialisation mode.** Upstream loses it; the port adds `av:distortionInitializationMode`.
- **Equidistant cameras.** Upstream's reader gives them the focal length of x for both axes. The port keeps both.
- **Observations.** Upstream writes them even with `--observations false`. The port leaves them out.
- **Constraints and ancestors.** `convertSfMFormat` drops both (it passes neither flag). The port keeps constraints with `--structure`, filtered like landmarks by view and describer type, and ancestors with `--views`.
- **Pose matrices.** Upstream inverts a general 4×4 matrix when writing and reading. The port transposes the rotation, which is exact; the two differ in the last bits.
- **Missing landmark layer.** The port fails rather than loading a scene without its landmarks.

In the PLY format:

- **Precision.** Upstream writes text files with six significant digits. The port writes as many as the `float` values need, so text and binary files hold the same numbers. Its reader also keeps `double` coordinates, which upstream rounds to `float`.
- **Input to `convertSfMFormat`.** Upstream drops every point of a `.ply` input: they have no describer type, and `--describerTypes` cannot name that. The port keeps them, without filtering, as type `unknown`, which upstream can read.
- **Colours out of range.** Upstream's reader lets them wrap around; the port clamps them.
- **Binary output** is asked for by `.bin.` in the file name. Upstream looks for it in the whole path.

Kept: reading flips the sign of y and z, writing does not. A scene written to `.ply` and read back is turned by half a turn about the x axis.

In the `.baf` format, which upstream writes and nothing reads:

- **Precision.** Upstream writes six significant digits. The port writes every number in full.
- **Image list.** Upstream names `<name>_imgList.txt` after the temporary file it renames the scene from, so the list is left under a random name.
- **Rig views.** Upstream gives a view that depends on its rig the rig's pose. The port gives it that camera's own pose.
- **Parts.** Upstream ignores which parts are selected. The port leaves out what is not.
- **Failures** to write the main file are reported; upstream reports only those of the image list.

The layout is upstream's, which has no distortion and names poses, not views, in observations. The views of a rig share a pose ID, so an observation cannot say which view's line it belongs to: the format does not describe rigs.

In ground truth datasets:

- **Projection matrices (`.bin`).** Upstream computes the pose as `Kᵀ P` where it needs `K⁻¹ P`, and leaves the camera 0×0 pixels, so the pose is wrong and the focal length infinite. The port gives the camera the size of the image.
- **Image paths.** Upstream keeps them relative if the folder was given that way. The port makes them absolute.
- **Two images with one number.** Upstream silently gives one view both. The port fails.
- **Long numbers.** A view ID is the first number in the image's name. One that does not fit 32 bits is cut off upstream; the port fails.

In `.sfm` output, a landmark of uninitialised type is written as `unknown`. Upstream fails on such a landmark, which it can get from a `.ply` or `.usd` input, because it has no name for the type.

Kept as upstream does it, though surprising: without `--describerTypes`, every landmark is dropped. The port warns. Meshroom passes the option unless no type is selected.

Also kept, in both formats: with `--extrinsics false` rigs are not written, but views still name them, so a scene with rigs cannot be read back.

Found while reading `cameraInit`:

- **Intrinsics.** Upstream gives views one intrinsic if a 32-bit hash of their camera is equal. On macOS it is equal for focal lengths such as 24, 35, 50 and 70 mm, and for pixel aspect ratios such as 0.5, 1 and 2. The port compares the values.
- **IDs** differ (see above). A view ID still depends on what upstream's depends on: file type and name, serial numbers, date, image size, and the folder or the file's modification time when the metadata says too little.
- **Equal view IDs.** Upstream silently keeps one of the images. The port gives the second another ID and warns.
- **Sensor database.** For an image with a make and no model, upstream takes the first sensor of that make. The port finds none.

What the port does not do yet:

- **Metadata** is EXIF, the resolution of JPEG, PNG and TIFF files, and EXR attributes. XMP, IPTC, maker notes, ICC profiles and text comments are not read, so these are missing: keys OpenImageIO derives itself (`ICCProfile:*`, `jpeg:subsampling`, `oiio:ColorSpace`); the body serial number that older Canon cameras put only in maker notes; anything that only XMP holds; metadata in PNG text chunks.
- **Formats.** JPEG, PNG, TIFF, EXR and WebP (WebP is untested). Camera RAW is refused. Other formats that upstream reads, such as BMP, are left out with a warning. Upstream cannot read HEIC either.
- **Lens correction profiles** are refused. **DNG color profiles** apply to RAW only.

## First port

`convertSfMFormat`. It exercises `av-core`, `av-cli`, `av-camera` and `av-sfmdata` and involves no numeric solver.

- **Done:** `.sfm` and `.json`, including older format versions, `.usda`, `.usdc` and `.usd` (Meshroom's default output is `.usda`, with the landmarks in a `.usdc` layer next to it), `.ply` and `.baf`, and reading ground truth datasets.
- **Missing:** `.abc` (deferred).

`baseline/compare_convert.py` compares it with upstream: apart from the changes above, the numbers are identical, except what upstream recomputes from a pose (within 1e-12).

`baseline/reference.sh` produces examples of the formats.

## Second port

`cameraInit`, in `av-image` (metadata, sensor database), `av-ingest` and the program.

`baseline/compare_camera_init.py` compares it with upstream: apart from the changes above, views, metadata and intrinsics are the same. The sensor database is upstream's `cameraSensors.db`, which the baseline downloads; the port does not ship it.
