# Known gaps

What the port cannot do yet, or does worse than upstream. Add a line when a gap appears, remove it when it is closed. Upstream's own bugs and quirks, kept or fixed, are not gaps; they are in [upstream-quirks.md](upstream-quirks.md).

## Images and metadata

| Gap | Why | Where |
| --- | --- | --- |
| Camera RAW is refused | Needs its own decoder (`rawler` or LibRaw), undecided | `av-image` |
| BMP, TGA, HDR, PNM, PSD, GIF, JPEG 2000 and others are left out with a warning | Only common photo formats have a reader | `av-image` |
| WebP metadata is untested (its pixels are compared) | No test file with metadata was made | `baseline/compare_camera_init.py` |
| XMP is not read: serial numbers or lens names that only XMP has are lost | `kamadak-exif` reads EXIF only | `av-image/src/metadata.rs` |
| Maker notes are not read: older Canon serial numbers and lens IDs, Sony effective sensor size | `kamadak-exif` does not decode them | `av-image/src/metadata.rs` |
| IPTC, ICC profiles, JPEG comments and PNG text chunks are not read | Nothing uses them so far; PNG text matters for images written by other tools | `av-image/src/metadata.rs` |
| Keys OpenImageIO derives (`jpeg:subsampling`, `oiio:ColorSpace`, ...) are not written | Specific to OpenImageIO | `av-image/src/metadata.rs` |
| EXR with channels other than gray, RGB or RGBA (layers only, luminance/chroma) is refused | Only what photos and renders use is read | `av-image/src/linear.rs` |
| A PNG that names another color space in its metadata is read as sRGB | PNG text chunks are not read | `av-image/src/pixels.rs` |
| DWAA and DWAB EXR gray values differ very slightly | The `exr` crate decodes them a little differently | `av-image/src/linear.rs` |
| EXR tagged rec709, Canon Log 2/3 or V-Log converts with differences in the last digits | The `ocio` crate | `av-image/src/color.rs` |
| Arithmetic-coded JPEG and palette TIFF pixels are refused; upstream reads them | The `image` crate cannot | `av-image/src/pixels.rs` |
| CMYK TIFF gray values differ by up to 1/255 | The `image` crate rounds differently | `av-image/src/pixels.rs` |
| In a truncated JPEG the missing part is filled differently | Decoder behaviour | `av-image/src/pixels.rs` |

## cameraInit

| Gap | Why | Where |
| --- | --- | --- |
| `--lensCorrectionProfileInfo` is refused when it holds `.lcp` profiles; a path without any, such as Meshroom's `${ALICEVISION_LENS_PROFILE_INFO}` when unset, is taken as none, as upstream does | Profile (XML) reader and interpolation not ported | `av-image` |
| DNG color profiles (`--colorProfileDatabase`) do nothing | They apply to RAW only | `av-image`, with RAW |
| The sensor database is not shipped | Upstream downloads it at build time; packaging is undecided | packaging |
| The color configuration (`config.ocio` and its tables) is not shipped; EXR needs it in `ALICEVISION_ROOT` or `ALICEVISION_OCIO` | Packaging is undecided | packaging |

## featureExtraction

| Gap | Why | Where |
| --- | --- | --- |
| On macOS memory still creeps up over long runs (one at a time, SIFT peaks at 0.75 GB for one 12 MP image and 1.3 GB after 164) | The system allocator keeps freed blocks; the largest buffers are reused, smaller ones are not. Setting `MallocLargeCache=0` avoids it | `av-ingest/src/features.rs` |
| Only `sift`, `sift_float`, `sift_upright` and `dspsift`; AKAZE, CCTag, AprilTag, OpenCV and RoMa describers are refused | Not ported | `av-features` |
| A `--workingColorSpace` other than sRGB is refused | Gray images are only converted to sRGB | `av-image` |
| Images with non-square pixels (`PixelAspectRatio` other than 1) are refused | Needs OpenImageIO's resampling filter; the Monstree set does not need it | `av-image` |
| VLFeat's affine shape adaptation, Hessian and Harris detectors and Laplacian scales are not ported | AliceVision's programs do not use them | `av-features/src/vlfeat/covdet.rs` |

## imageMatching

| Gap | Why | Where |
| --- | --- | --- |
| The vocabulary tree (`vlfeat_K80L3.SIFT.tree`, 266 MB) is not shipped: the methods that use it need `--tree`, which Meshroom takes from `ALICEVISION_VOCTREE` | Upstream downloads it at build time; packaging is undecided | packaging |
| No `Frustum` method, nor `FrustumOrVocabularyTree` on scenes with all poses known | Upstream tests whether two view cones meet with a linear programming solver, not yet chosen | `av-matching` |

## featureMatching

| Gap | Why | Where |
| --- | --- | --- |
| Only `sift`, `sift_float`, `sift_upright` and `dspsift` features are matched | As featureExtraction | `av-features/src/regions.rs` |
| `BRUTE_FORCE_HAMMING` is refused | It compares binary descriptors (AKAZE MLDB), which are not ported | `av-matching/src/photometric.rs` |
| `--matchFromKnownCameraPoses` can match one point to two places | Its matches do not pass the duplicate filter, as upstream. Proposed: the same one-match-per-position rule, ranked by distance ratio; not measured | `av-matching/src/known_poses.rs` |
| `--guidedMatching` with `fundamental_matrix`, `fundamental_with_distortion` or `essential_matrix` can match one point to two places | The same | `av-matching/src/geometry/guided.rs` |
| `--matchFromKnownCameraPoses` takes time in proportion to the product of the two feature counts | Every feature is tested against every epipolar line; upstream's shortcut misses matches | `av-matching/src/known_poses.rs` |
| The speed on x86_64 is not measured, and processors without AVX2 use much slower code | Only run under Rosetta; no kernel for SSE | `av-matching/src/search` |
| Pairs of equidistant (fisheye) cameras are not compared with upstream | No test images | `baseline/compare_matching.py` |

## relativePoseEstimating

| Gap | Why | Where |
| --- | --- | --- |
| Equidistant (fisheye) and equirectangular (360°) cameras are not compared with upstream: only their camera models, not what the programs make of their images | No test images | `av-matching`, `av-sfm` |

## sfmBootstrapping

| Gap | Why | Where |
| --- | --- | --- |
| `--method depth` is refused (Meshroom's camera tracking with depth) | Not ported; resection, which it needs, now is | `av-sfm` |
| `--method mesh` and `mesh_single` are refused (Meshroom's camera tracking with LiDAR) | Need mesh reading and ray casting, upstream's from Geogram, not yet chosen | `av-sfm` |

## sfmExpanding

| Gap | Why | Where |
| --- | --- | --- |
| Camera rigs are refused | Calibrating a rig and adjusting it are not ported | `av-sfm` |
| `--meshFilename` is refused (Meshroom's camera tracking with LiDAR) | Needs mesh reading and ray casting, as `sfmBootstrapping` | `av-sfm` |
| Tracks with depths are refused unless `--enableDepthPrior 0` | Depths are not part of the port's adjustment | `av-sfm/src/expand.rs`, `bundle.rs` |
| `--useTemporalConstraint` and `--enableObservationsWeighting` are refused; both are off by default | Not ported | `av-sfm` |
| The local bundle adjustment, which starts at 100 poses, is not compared with upstream | No test set that large | `av-sfm/src/local.rs` |
| On macOS the peak memory on 41 views is 2.5 GB, of which about 2 GB was freed and is still held by the system allocator: with `MallocLargeCache=0` it is 0.4 GB (0.8 GB writing `.sfm`), in the same time. Still below upstream's 3.7 to 4.1 GB (2.7 GB with the same setting) | As in `featureExtraction`; the adjustment allocates its arrays anew each time, ever larger | `av-solver`, `av-sfm` |

## sfmTransform

| Gap | Why | Where |
| --- | --- | --- |
| `--method from_lineup` is refused (placing an object by hand in Meshroom) | Needs mesh reading and ray casting, as `sfmBootstrapping` | `av-sfm/src/align.rs` |
| `from_gps`, `from_markers` and `from_depthmaps` are only compared on data made from a scene | No images with markers or depth maps | `baseline/compare_transform.py` |

## Bundle adjustment

| Gap | Why | Where |
| --- | --- | --- |
| Only pinhole cameras with `radialk3` or no distortion, so `sfmExpanding` refuses fisheye, 360° and other distortion models | Each needs its derivatives written | `av-sfm/src/bundle.rs` |
| Surveys, constraints and rotation priors are refused | Not ported | `av-sfm/src/bundle.rs` |
| The reduced system of the cameras is solved dense, on one thread: fine for hundreds of cameras, not for thousands | Not needed yet | `av-solver/src/schur.rs` |
| The linear step is three times slower than upstream's on one thread | Not optimised yet; most of its time is in assembling the cameras' system | `av-solver/src/schur.rs` |

## Scenes

| Gap | Why | Where |
| --- | --- | --- |
| No Alembic (`.abc`); Meshroom's photogrammetry template does not need it | C++ only: to be compiled from source with a small bridge | `av-sfmdata` |

## All programs

| Gap | Why | Where |
| --- | --- | --- |
| Only `cameraInit`, `featureExtraction`, `imageMatching`, `featureMatching`, `tracksBuilding`, `relativePoseEstimating`, `sfmBootstrapping`, `sfmExpanding`, `sfmTransform`, `sfmColorizing` and `convertSfMFormat` exist | Work in progress | `crates/alicevision` |
| `--maxCoresAvailable` only affects `featureExtraction`, `featureMatching`, `tracksBuilding`, `relativePoseEstimating`, `sfmBootstrapping`, `sfmExpanding`, `sfmColorizing` and `imageMatching`, `--maxMemoryAvailable` only the first | `featureMatching` loads the features of its pairs at once, as upstream does; the rest runs on one thread | `av-cli` |
| Only built and tested on macOS (arm64); `featureMatching` also under Rosetta, and it type-checks for Windows | No other machine or baseline | whole workspace |
| Meshroom nodes that import `pyalicevision` do not work | No Python bindings; needs the deferred C/C++ API | not started |

## Meshroom

| Gap | Why | Where |
| --- | --- | --- |
| Computing runs on this machine only: no render-farm submitters, and no `meshroom_compute` or `meshroom_batch` command line | Not built yet | `meshroom-core/src/compute.rs` |
| Stop stops the whole computation: a single node cannot be stopped while the others go on, nor a computation run by another program | Not built yet | `meshroom/src/app.rs` |
| The project cannot be edited while it computes; upstream locks only the nodes being computed | Simpler; the computation works on a copy of the project | `meshroom/src/app.rs` |
| Computing writes no `<chunk>.statistics` (CPU, memory and GPU use over time), so the statistics tab shows only what upstream's Meshroom computed | Not built yet | `meshroom-core/src/compute.rs` |
| The camera response chart was only tested on a file written by hand: `LdrToHdrCalibration` is not ported, and no project here has one computed by upstream | No HDR dataset computed yet | `meshroom/src/response.rs` |
| `--maxMemory` and `--maxCores` are not given to programs from a Linux cgroup's limits | Upstream reads cgroup files; not ported | `meshroom-core/src/evaluate.rs` |
| The graph editor has no cut, copy and paste, alignment, colour menu, backdrops, auto-layout, search, Alt-click to select the following nodes, Ctrl+Alt line to cut edges, or Delete Data; groups and list items are not expanded as pins | Not built yet | `meshroom/src/graph.rs` |
| No Save As Template, Open Template or Import Project | Saving a template, its information dialog and importing a project are not built yet | `meshroom/src/app.rs` |
| Importing images: the folder they came from is not remembered between sessions (upstream's recent imported folders); images dropped on the graph editor make a `CameraInit` below the graph, not at the pointer; no Rebuild Intrinsics or Remove All Images; while images are imported, nothing else can be imported; drops tested only through the screenshot switch, not with a real drag | Not built yet | `meshroom/src/app.rs`, `meshroom/src/importing.rs` |
| Keyable (animated) values and shapes are not edited in the node editor | Not built yet | `meshroom/src/inspector.rs` |
| No status or files tabs, and the statistics tab has no summary of all chunks (time, cumulated time). Charts have no "ALL" box to hide and show every line at once: the legend hides them one by one | Not built yet | `meshroom` |
| The home page has no plugin manager, no news of a newer release, no sponsors' logos and no recent templates; its logo is drawn still, not animated | Plugins are out of scope; the release check needs network access, not yet discussed; the logos are upstream's to show; the animation is a GIF, which needs another decoder | `meshroom/src/home.rs` |
| On Windows the recent projects are not shared with upstream: they are kept in `%APPDATA%\AliceVision\Meshroom.ini`, in Qt's INI format | Upstream's `QSettings` uses the registry there: not read | `meshroom/src/recent.rs` |
| The 3D viewer shows SfMData only (`.sfm`, `.json`, `.usda`, `.usdc`, `.ply`): no meshes, Alembic or textures, no depth maps | Meshes need a reader to be chosen; Alembic is not read by the port | `meshroom/src/scene.rs` |
| Shapes are only shown: they cannot be placed, moved or selected, the node editor has no shape editor to hide them, and survey points are not picked in 3D | Not built yet | `meshroom/src/shapes.rs` |
| Over a node's output images, features and shapes are not turned by an Exif orientation | Only the gallery's images have their metadata read | `meshroom/src/app.rs` |
| The 2D viewer shows no histogram, waveform or vector scope, no HDR, lens-distortion, panorama, fisheye-circle, Phong or colour-checker view, and cannot compare images; shows camera RAW files not at all | Not built yet; most need QtAliceVision's readers ported; RAW is not read by the port | `meshroom/src/viewer2d.rs` |
| The image metadata shows GPS as coordinates and a link to OpenStreetMap, not upstream's embedded map; only the gallery's own images have metadata | A map needs a tile crate and network access, not yet discussed; node outputs' headers are not read | `meshroom/src/viewer2d.rs` |
| The sequence player plays the gallery's images only, not a node's sequence outputs, and has no fetch, cache settings or sync options | Not built yet | `meshroom/src/viewer2d.rs` |
| The gallery has no list layout, search, view IDs, context menu, intrinsics table or SfMTransform centre badge, and cannot add or remove images | Not built yet | `meshroom/src/gallery.rs` |
| Thumbnails are made from the whole decoded image and kept in memory only; upstream keeps them on disk | Decoding JPEG at a reduced size needs another decoder | `meshroom/src/images.rs` |
| Images whose files change are only read again on F5 | Files are not watched | `meshroom` |
| System fonts were only seen on macOS; the Windows code was type-checked, the Linux one not built | No Windows or Linux machine here | `meshroom/src/fonts.rs` |
| File dialogs are not children of the window: an overlay keeps the window from being used meanwhile. On Linux they need an XDG desktop portal; without one, none opens | `rfd` runs on a thread of its own, which cannot hold the window's handle; GTK is left out | `meshroom/src/dialogs.rs` |
| `--import`, `--importRecursive`, `--save`, `--new`, `--latest`, `--output`, `--submitLabel` and `--env-help` are refused | Not built yet | `meshroom/src/cli.rs` |
| A node being computed by another program is not followed: press F5 | Not built yet | `meshroom` |
| `SketchfabUpload`, which is Python code upstream, cannot run: a computation that needs it is refused | Uploading needs network access, not yet discussed | `meshroom-core/src/process.rs` |
| `SfMFilter`'s `match()` takes the `regex` crate's syntax, which lacks Python's look-around and back-references | The `regex` crate in place of Python's `re` | `meshroom-core/src/filter.rs` |
| Nodes of another major version than here are reported, not opened | Upstream's compatibility mode is not ported | `meshroom-core/src/evaluate.rs` |
| Dynamic outputs have no value, and computing writes no values file for them | They are read from what a computation wrote | `meshroom-core` |
| Nodes of third-party plugins are unknown; their project data is kept | Out of scope by decision | `meshroom-core` |
| Meshroom's own node types (`Backdrop`, `CopyFiles`, `InputFile`, among others) are unknown too, as are those of other plugins (`ImageSegmentationSam3`, `MoGe`); AliceVision's pipelines use both | Only AliceVision's descriptions were exported | `meshroom-core/nodes` |
| A node linked to one of an unknown type gets no id, command line or attributes in the node editor | Its values depend on what that node gives | `meshroom-core/src/evaluate.rs` |

## depthMapEstimation, depthMapFiltering

| Gap | Why | Where |
| --- | --- | --- |
| `depthMapFiltering` ignores `--backend` and has one CPU path; its normal maps use the GPU kernel | There is one backend | `depth_map_filtering.rs` |
| No custom patch patterns | Not on by default | `similarity.rs` |
| Not ported: custom patch patterns (`--sgmUseCustomPatchPattern`, `--refineUseCustomPatchPattern`), a scale that is not a power of two, `--sgmScale` and `--refineScale` both above 1, the intermediate exports but the depth, similarity and pixel size maps of the steps (`_sgm`, `_sgmUpscaled`, `_refinedFused`), the tile pattern. One GPU only | Not on by default | `depth_map_estimation.rs` |
| Depth map headers lack what OpenImageIO adds itself: a `capDate` of now for a view without `DateTime`, and `colorInteropID` | Nothing reads them | `av-image/src/write.rs` |
| The pyramid's first level is not blurred and downscaled, as upstream does when the scales of semi-global matching and refinement are both above 1 | Not on by default | `pyramid.rs` |
| Depth map images must be linear EXR, as `prepareDenseScene` writes them | No other format or color space is converted to linear | `av-image/src/linear.rs` |
| Half-precision math is matched to upstream's CPU build for the pyramid; the similarity volume still differs in 2 % of values | Unexplained | `similarity.rs` |
| GPU kernels run on macOS only | Other CubeCL backends aren't wired up or tested | `av-depthmap/Cargo.toml` |

## Deferred by decision

| Gap | Why | Where |
| --- | --- | --- |
| PopSift and other CUDA code | Optional in upstream | `av-features` |
| GPU computing across platforms | To be discussed | not started |
| C or C++ API | Executables first | not started |

## Limits of the comparison

| Gap | Why | Where |
| --- | --- | --- |
| JPEG-compressed TIFFs cannot be compared | The baseline's libtiff has no JPEG support | `baseline/` |
| Gray values, color conversion and VLFeat are bit-exact against the arm64 baseline only; another upstream build may round differently | Its compiler decides what is fused, its math library rounds its own way | `av-image/src/pixels.rs`, `av-features/src/vlfeat` |
| The geometric matches of arm64 and x86_64 builds differ in about one match of a thousand (measured with `nalgebra`'s SVD, not since) | Their math libraries round differently | `av-robust`, `av-multiview` |
| `relativePoseEstimating` differs from upstream on about half of the pairs of the test set, usually by less than a degree | Its random estimation is that sensitive to rounding: the port differs as much from itself with positions changed in the 13th digit | `baseline/compare_relative_poses.py` |
| The JPEG decoder's AVX2 code is not compared | No x86_64 machine; Rosetta offers AVX2 only with `ROSETTA_ADVERTISE_AVX=1`, and it has not been compared that way | `baseline/compare_decode.py` |
