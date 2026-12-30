# Known gaps

What the port cannot do yet, or does worse than upstream. Add a line when a gap appears, remove it when it is closed. Upstream's own bugs and quirks, kept or fixed, are not gaps; they are in [upstream-quirks.md](upstream-quirks.md).

## Version

The libraries and programs are called 3.4.0-develop, as upstream's `version.hpp` says at the commit the port follows (`fd2149b`, 2026-12-16). The release 3.4.0 (2026-12-24) branched off earlier. What it has beyond the commit is in the port too: the search in the sensor database, the distortion model `3deanamorphic4fisheye`, and the reworked `checkerboardDetection` (2.1) and `distortionCalibration` (6.1).

| Gap | Why | Where |
| --- | --- | --- |
| `cameraInit` (13.1), `imageMatching` (2.2) and `keyframeSelection` (5.2) are ahead of the release's 12.1, 2.1 and 5.1 | The release branched off before | `plugins/alicevision/programs.list` |

## Images and metadata

| Gap | Why | Where |
| --- | --- | --- |
| Camera RAW needs the feature `lgpl` (on by default); without it RAW files are refused | `rawler` is under the LGPL-2.1 | `av-image/src/raw.rs` |
| RAW images are developed by `rawler`, not LibRaw: the image is what the camera's own pictures show, up to 56 pixels narrower and 30 lower than upstream's, and 0 to 18 % brighter by camera, as `rawler` knows a lower saturation level. A project started with upstream on RAW files must recompute `CameraInit` | See "Camera RAW" in `design.md` | `av-image/src/raw.rs` |
| RAW from sensors with diagonal rows (Fujifilm Super CCD) and from cameras `rawler` does not know is refused; mirrored orientations are not mirrored back, as upstream does | Rare | `av-image/src/raw.rs` |
| A damaged RAW file, or one of a kind `rawler` did not foresee, can end the program instead of giving an error | `rawler` panics in places, and release builds abort on a panic | `rawler` |
| Of a RAW file's metadata only the usual EXIF and GPS fields are read, not `raw:*` and maker notes | Nothing uses them so far | `av-image/src/raw.rs` |
| RAW is compared with LibRaw on nine files (Canon CR2 and CR3, Nikon, Sony, Fujifilm X-Trans, Panasonic, Olympus, DJI and Apple DNG), not with upstream itself, nor in a whole reconstruction | No RAW photo set here | `baseline/compare_raw.py` |
| BMP, TGA, HDR, PNM, PSD, GIF, JPEG 2000 and others are left out with a warning | Only common photo formats have a reader | `av-image` |
| HEIC photos are read by the system, so their values differ slightly between systems: between macOS and Linux, 97 % of an iPhone photo's by at most 1 of 255. Not compared with upstream | HEVC is patented, so no decoder is to be part of our programs | `av-image/src/heif.rs` |
| On Windows, HEIC was only type-checked, and may need two extensions from the Microsoft Store; the error names them. On Linux it needs libheif with its decoder for HEVC, which Ubuntu does not install by itself and Fedora leaves to RPM Fusion. The Flatpak was not tried | No Windows machine here | `av-image/src/heif` |
| HEIF images that are cropped by their description are refused, and AVIF and Canon's `.hif` are not read | The systems treat cropping differently; no test files | `av-image/src/heif.rs` |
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
| DNG color profiles (`--colorProfileDatabase`, `--rawColorInterpretation DCPLinearProcessing` or `DCPMetadata`) are not supported: RAW images then fail, or with `--errorOnMissingColorProfile 0` get the camera's white balance | Not ported | `programs/camera_init.rs` |
| The sensor database and the color configuration (`config.ocio` and its tables) are only in Meshroom's packages: programs run from a build need `ALICEVISION_SENSOR_DB` and, for EXR, `ALICEVISION_OCIO` (or `ALICEVISION_ROOT`) | A build does not install data | `tools/bundler` |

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
| The vocabulary tree (`vlfeat_K80L3.SIFT.tree`, 266 MB) is not in the repository: the methods that use it need `--tree`, which Meshroom takes from `ALICEVISION_VOCTREE`, downloading the tree when a node needs it | Upstream downloads it at build time | `meshroom-core/src/downloads.rs` |
| No `Frustum` method, nor `FrustumOrVocabularyTree` on scenes with all poses known | Upstream tests whether two view cones meet with a linear programming solver, not yet chosen | `av-matching` |

## featureMatching

| Gap | Why | Where |
| --- | --- | --- |
| Only `sift`, `sift_float`, `sift_upright` and `dspsift` features are matched | As featureExtraction | `av-features/src/regions.rs` |
| `BRUTE_FORCE_HAMMING` is refused | It compares binary descriptors (AKAZE MLDB), which are not ported | `av-matching/src/photometric.rs` |
| `--matchFromKnownCameraPoses` can match one point to two places | Its matches do not pass the duplicate filter, as upstream. Proposed: the same one-match-per-position rule, ranked by distance ratio; not measured | `av-matching/src/known_poses.rs` |
| `--guidedMatching` with `fundamental_matrix`, `fundamental_with_distortion` or `essential_matrix` can match one point to two places | The same | `av-matching/src/geometry/guided.rs` |
| `--matchFromKnownCameraPoses` takes time in proportion to the product of the two feature counts | Every feature is tested against every epipolar line; upstream's shortcut misses matches | `av-matching/src/known_poses.rs` |
| On an x86-64 Mac, processors without AVX2 use much slower code; elsewhere they are not supported ([x86-64-v3](design.md#x86-64-v3)) | No kernel for SSE | `av-matching/src/search` |
| Pairs of equidistant (fisheye) cameras are not compared with upstream | No test images | `baseline/compare_matching.py` |

## relativePoseEstimating

| Gap | Why | Where |
| --- | --- | --- |
| Equidistant (fisheye) and equirectangular (360°) cameras are not compared with upstream: only their camera models, not what the programs make of their images | No test images | `av-matching`, `av-sfm` |

## sfmBootstrapping

| Gap | Why | Where |
| --- | --- | --- |
| `--method mesh` and `mesh_single` are not compared with upstream, only with a film whose cameras are known | The baseline was not built when they were ported | `av-sfm/src/bootstrap.rs` |

## sfmExpanding

| Gap | Why | Where |
| --- | --- | --- |
| Depths in tracks (`depthmapTracksInjecting`, `sfmBootstrapping --method depth`, `--enableDepthPrior`) are not compared with upstream, only with scenes whose cameras are known | The baseline was not built when they were ported | `av-sfm` |
| Camera rigs are refused | Calibrating a rig and adjusting it are not ported | `av-sfm` |
| `--meshFilename` and survey points are not compared with upstream, only with scenes whose cameras are known | As `sfmBootstrapping` | `av-sfm` |
| `--enableObservationsWeighting` is refused, and with `--useTemporalConstraint` a `--tscLand2ViewsRegWeight` or `--tscTrajLengthRegWeight` other than 0; all are off by default | Not ported | `programs/sfm_expanding.rs` |
| The local bundle adjustment, which starts at 100 poses, is not compared with upstream | No test set that large | `av-sfm/src/local.rs` |
| On macOS the peak memory on 41 views is 2.5 GB, of which about 2 GB was freed and is still held by the system allocator: with `MallocLargeCache=0` it is 0.4 GB (0.8 GB writing `.sfm`), in the same time. Still below upstream's 3.7 to 4.1 GB (2.7 GB with the same setting) | As in `featureExtraction`; the adjustment allocates its arrays anew each time, ever larger | `av-solver`, `av-sfm` |

## nodalSfM

| Gap | Why | Where |
| --- | --- | --- |
| Camera rigs are refused | As in `sfmExpanding` | `av-sfm` |
| Tried only on made-up scenes, and not compared with upstream's program. Fisheye cameras only in a test of the library | No nodal footage here, and no baseline where it was ported | `av-sfm/src/nodal.rs` |

## sfmTransform

| Gap | Why | Where |
| --- | --- | --- |
| `--method from_lineup` is refused (placing an object by hand in Meshroom) | Not built yet; the ray casting it needs is there (`av_mesh::RayMesh`) | `av-sfm/src/align.rs` |
| `from_gps`, `from_markers` and `from_depthmaps` are only compared on data made from a scene | No images with markers or depth maps | `baseline/compare_transform.py` |

## Bundle adjustment

| Gap | Why | Where |
| --- | --- | --- |
| Cameras other than pinhole with `radialk3` are not compared with upstream over a whole adjustment or reconstruction: their residuals and derivatives equal upstream's, and the rest is tested on made-up scenes | No test images | `av-sfm/src/bundle.rs`, `baseline/compare_derivatives.py` |
| Surveys, constraints to points and rotation priors are refused; 2D constraints and those between rotations are only used for panoramas | Not ported | `av-sfm/src/bundle.rs` |
| The reduced system of the cameras is solved dense, on one thread: fine for hundreds of cameras, not for thousands | Not needed yet | `av-solver/src/schur.rs` |
| The linear step is three times slower than upstream's on one thread | Not optimised yet; most of its time is in assembling the cameras' system | `av-solver/src/schur.rs` |

## Scenes

| Gap | Why | Where |
| --- | --- | --- |
| Alembic (`.abc`) is pure Rust and Ogawa only: HDF5 archives and wide-string properties are refused, and object hashes are written as zeros (no reader checks them) | HDF5 is a C library; nothing Meshroom produces uses the rest | `av-alembic`, `av-sfmdata/src/abc/` |
| Reading older scenes is compared with upstream's files of versions 1.2.0 to 1.2.12, not 1.2.14 | Upstream's own tests write that one, so it is not in its repository | `av-sfmdata/tests/abc.rs` |
| `exportAnimatedCamera` writes only `--undistortedImageType` jpg, png and exr (not tif and the other types), and skips cameras that are not pinhole-like with a warning | Upstream casts every camera to `Pinhole` unchecked | `programs/export_animated_camera.rs` |
| `exportMeshroomMaya`'s proxies and thumbnails are checked against upstream only on the six Monstree views: the JPEG files differ by the encoder (mean 0.013 on the proxies) | The resampling is upstream's, the JPEG encoder is not | `programs/export_meshroom_maya.rs` |

## Camera tracking

| Gap | Why | Where |
| --- | --- | --- |
| Videos on Linux need the distribution's GStreamer with its FFmpeg plugin; the error names the packages. Tried on Debian 13 (arm64) only | Nothing of FFmpeg or GStreamer is to be part of our programs | `av-video/src/gstreamer.rs` |
| On Linux and Windows, only QuickTime and MP4 files tell the camera, the lens and how to turn the frames | Others rarely do | `av-video/src/quicktime.rs` |
| On macOS, only videos that the system reads: mostly `.mov`, `.mp4` and `.m4v`, not `.mkv`, `.webm`, `.wmv` or `.flv` | GStreamer is only offered on Windows, where also HEVC may be missing | `av-video/src/macos.rs` |
| Videos on Windows were only tried with CrossOver, which has a Media Foundation of its own. The tests pass there; with an iPhone's HEVC film, it starts at a random frame at times and hangs when jumping past the first second, in its own decoder | No Windows at hand; to be tried on a real one | `av-video/src/foundation.rs` |
| On Windows and Linux, HDR colors are 1.4 of 255 levels off what macOS makes of the same frame, by the mean, and about 10 at most. Keyframes chosen by motion can differ by a frame: 2 of 40 in a film | The rule macOS uses for HLG is not published; ours is fitted to measurements | `av-video/src/yuv.rs` |
| The frames of a video are not compared with upstream's. Decoders make colors of brightness and color differences a little differently | No baseline has OpenCV with videos | `av-video` |
| Masks for a video have to be as many images as it has frames, in the same order; upstream also takes a video of masks | Rare | `av-keyframe/src/selection.rs` |
| The pixels' shape of anamorphic videos is ignored, as upstream does | No such video at hand | `av-video` |
| Keyframes written as jpg or png have no metadata; those written as EXR do | As the images other programs write | `programs/keyframe_selection.rs` |
| `keyframeSelection`'s scores are compared with OpenCV on made-up frames, not with a run of upstream. OpenCV shrinks images a little differently on some processors, which changes the scores by up to 0.6 % | The port does what OpenCV's own code does, not its variants for one processor | `av-keyframe/src/flow.rs`, `keyframes.rs` |
| `applyCalibration`, `sfmTransfer`, `sfmTriangulation`, `convertDistortion`, `exportDistortion`, `meshDecimate` and the smoothing of the camera's path are not compared with upstream | No baseline has them; they are checked by tests and by the whole template on a made-up film | `plugins/alicevision/tests/camera_tracking.rs` |
| `checkerboardDetection` and `distortionCalibration` are tried on real photos of ordinary lenses only (OpenCV's samples and Udacity's car camera, where the distortion is within 0.2 pixels of what OpenCV finds, by the median). Anamorphic lenses, fisheyes and nested boards were only made up, and the calibration is not compared with upstream's | No such photos are freely available; upstream's calibration needs Ceres | `av-calibration/src/checkerboard`, `av-calibration/src/lens` |
| The squeeze of an anamorphic lens (`--handleSqueeze`) is unsure from one or two pictures of a small board: 0.97 instead of 1 from two real ones. More than 25 % is a warning | Squeeze and tilt of the board look much alike | `av-calibration/src/lens/boards.rs` |

## HDR

| Gap | Why | Where |
| --- | --- | --- |
| `LdrToHdrCalibration` does not write upstream's chart, `response_<intrinsic>_<method>.html` | Meshroom draws the response itself | `programs/ldr_to_hdr_calibration.rs` |
| `--calibrationMethod grossberg` works only with `--channelQuantizationPower 10` | Its model is a table of 1024 values; upstream has no other either, and then writes the mean curve | `av-hdr/src/calibration/grossberg.rs` |
| Tried only on made-up images: no real bracketed photos, and no whole run of upstream's programs to compare with (`compare_hdr.py` compares the stages with upstream's own code) | No HDR dataset, and no baseline where it was ported | `av-hdr`, `programs/hdr.rs` |

## Panorama

| Gap | Why | Where |
| --- | --- | --- |
| `panoramaRefining` and `panoramaRigging` are missing | Not ported; Meshroom's panorama templates do not use them | `plugins/alicevision` |
| Panoramas are written as EXR by rows, not by tiles, and only as EXR (`PanoramaMerging` also offers jpg, png and tif) | The `exr` crate writes only what it has whole in tiles. The port reads either; upstream's `panoramaPostProcessing` needs tiles | `av-image/src/strips.rs` |
| A panorama in the camera's own colors (`no_conversion`) is refused by `panoramaPostProcessing` | Needs DCP profiles, see `cameraInit` | `programs/panorama_post_processing.rs` |
| `panoramaEstimation` does not write `BA_before.abc`, `BA_after.abc`, its HTML report or graphs | For debugging; nothing reads them | `programs/panorama_estimation.rs` |
| Tried only on made-up photos: no real ones, so the direction in which `panoramaPrepareImages` turns images by `raw:flip` is not verified | No data set here | `plugins/alicevision/tests/panorama.rs` |
| Not compared with upstream: warping, bundle adjustment, `L1_minimization`, the fisheye circle, merging and post-processing. The seams, all of the blending and `L2_minimization` are; the rest is checked against the made-up world | Need upstream's cameras, Ceres or OpenImageIO, so a baseline | `baseline/compare_panorama.py`, `baseline/compare_rotation_averaging.py` |

## All programs

| Gap | Why | Where |
| --- | --- | --- |
| Only `cameraInit`, `featureExtraction`, `imageMatching`, `featureMatching`, `tracksBuilding`, `relativePoseEstimating`, `sfmBootstrapping`, `sfmExpanding`, `sfmTransform`, `sfmColorizing`, `convertSfMFormat`, `intrinsicsTransforming`, `exportImages`, `depthMapEstimation`, `depthMapFiltering`, `meshing`, `meshFiltering`, `texturing`, `LdrToHdrSampling`, `LdrToHdrCalibration`, `LdrToHdrMerge`, `panoramaPrepareImages`, `panoramaInit`, `panoramaEstimation`, `panoramaWarping`, `panoramaSeams`, `panoramaCompositing`, `panoramaMerging`, `panoramaPostProcessing`, `sfmMerge`, `sfmTriangulating`, `tracksMerging`, `depthmapTracksInjecting`, `keyframeSelection`, `applyCalibration`, `sfmTransfer`, `sfmTriangulation`, `convertDistortion`, `exportDistortion`, `meshDecimate`, `checkerboardDetection`, `distortionCalibration`, `nodalSfM`, `imageProcessing`, `colorCheckerDetection` and `colorCheckerCorrection` exist | Work in progress | `plugins/alicevision` |
| `--maxCoresAvailable` only affects `featureExtraction`, `featureMatching`, `tracksBuilding`, `relativePoseEstimating`, `sfmBootstrapping`, `sfmExpanding`, `sfmColorizing` and `imageMatching`, `--maxMemoryAvailable` only the first | `featureMatching` loads the features of its pairs at once, as upstream does; the rest runs on one thread | `av-cli` |
| Only built and tested on macOS (arm64); `featureMatching` also under Rosetta, and it type-checks for Windows | No other machine or baseline | whole workspace |
| Meshroom nodes that import `pyalicevision` do not work | No Python bindings; needs the deferred C/C++ API | not started |
| `photometricStereo`, `normalIntegration`, `lightingCalibration`, `lightingEstimation` and `sphereDetection` are not to be ported (decided 2026-12-28). Meshroom still offers their nodes and the templates `photometricStereo` and `multiViewPhotometricStereo`, which cannot be computed | Upstream is about to remove them for a plugin of their own ([#2302](https://github.com/alicevision/AliceVision/pull/2302), open on that day). Once it is merged, remove the nodes, the templates and the empty crate `av-photometry` | `meshroom-core/nodes`, `tools/bundler/data/templates` |

## Meshroom

| Gap | Why | Where |
| --- | --- | --- |
| Computing runs on this machine only: no render-farm submitters, so `meshroom_batch --submit` is refused, and none of upstream's other tools (`meshroom_submit`, `meshroom_createChunks`, `meshroom_status` and so on) | Not built yet | `meshroom-core/src/compute.rs`, `meshroom-cli` |
| `meshroom_batch` cannot set graph inputs (`-gi`), as `GraphInput` nodes are not ported, and takes images only for `CameraInit` nodes, not files for `InputFile` | No template of ours has graph inputs; files for `InputFile` are not built yet | `meshroom-cli/src/batch.rs` |
| The commands stop cleanly on Ctrl+C, but not when killed (`kill`, a closed terminal): then the program of the node being computed goes on, and the node stays marked as running until `--forceStatus` | The crate handles those signals only together with the one that `nohup` ignores | `meshroom-cli/src/execute.rs` |
| Stop stops the whole computation: a single node cannot be stopped while the others go on, nor a computation run by another program | Not built yet | `meshroom/src/app.rs` |
| The project cannot be edited while it computes; upstream locks only the nodes being computed | Simpler; the computation works on a copy of the project | `meshroom/src/app.rs` |
| Some steps have a name but no progress of their own, so the percentage stands still in them: reading and writing scenes and meshes, dividing the space and cutting the surface out in `meshing`, unwrapping the mesh in `texturing`. While `sfmExpanding` places cameras, it moves on with each group of them | One call without items to count, or into a crate that tells nothing | `plugins/alicevision/src/programs` |
| The Task Manager can stop the computation and open a node's folder, but has not upstream's Restart Task, Skip Task, Pause, Resume, Interrupt and Restart All Error Tasks | The port computes one queue on its own; no pausing or skipping in it yet | `meshroom/src/tasks.rs` |
| The statistics have no GPU memory total (CubeCL does not say), no GPU temperature, and no GPU at all for programs sampled from outside (upstream's, plugins'); the statistics tab does not draw the process's own curves | CubeCL reports no device memory size; a program's GPUs are known only inside it | `av-telemetry`, `av-depthmap/src/backend.rs` |
| GPU utilization was read only on an Apple M4 Pro (Metal); NVML, AMD's and Intel's files and Windows' counters are CubeCL's and untested here | No such hardware here | `av-depthmap/src/backend.rs` |
| The sampling interval is not kept between sessions, and Stop still kills the program: the channel has no command to stop it cleanly | Meshroom keeps no settings yet; a clean stop needs points in each program to stop at | `meshroom/src/app.rs`, `av-telemetry/src/protocol.rs` |
| The camera response chart was not looked at with a response `LdrToHdrCalibration` computed, only with a file written by hand in the same format | No HDR dataset computed yet | `meshroom/src/response.rs` |
| `--maxMemory` and `--maxCores` are not given to programs from a Linux cgroup's limits | Upstream reads cgroup files; not ported | `meshroom-core/src/evaluate.rs` |
| The graph editor has no backdrops, and groups and list items are not expanded as pins | Not built yet | `meshroom/src/graph.rs` |
| No Save As Template, Open Template or Import Project | Saving a template, its information dialog and importing a project are not built yet | `meshroom/src/app.rs` |
| Importing images: the folder they came from is not remembered between sessions (upstream's recent imported folders); images dropped on the graph editor make a `CameraInit` below the graph, not at the pointer; no Rebuild Intrinsics or Remove All Images; while images are imported, nothing else can be imported; drops tested only through the screenshot switch, not with a real drag | Not built yet | `meshroom/src/app.rs`, `meshroom/src/importing.rs` |
| Packages only for macOS (`Meshroom.app`, for one architecture, no DMG or notarisation) and Windows (an x86-64 NSIS installer, unsigned). Those for Linux are not signed and not in a repository | Signing needs keys | `tools/bundler` |
| Linux packages compute on the GPU with Vulkan only | CUDA and ROCm are to be packages of their own, with real dependencies on their runtimes | `tools/bundler/src/linux.rs` |
| The Flatpak is a single file, which is not updated, and may not start programs outside of its sandbox: `ScenePreview` draws meshes with Blender only after the user allows it | Updates need a repository that we host; the permission would end the sandbox for everyone | `tools/bundler/src/linux/flatpak.rs`, `plugins/scene-preview/src/blender.rs` |
| One of three MPEG-2 films tried cannot be read in the Flatpak ("it has no frames"), but with the `.deb` on Debian 13 | The runtime has another version of GStreamer (1.28.6); not looked into | `av-video/src/gstreamer.rs` |
| On Linux, Meshroom was only tried in containers, with a processor that plays the GPU: never on a real desktop or graphics card, nor were depth maps computed | No Linux machine here | `tools/bundler/linux` |
| `MeshroomWorker` has loaded libraries only on macOS and Linux. For Windows it was type-checked, nothing more | No such machine here | `meshroom-worker/src/main.rs` |
| A plugin with a library that a user downloads for macOS may be blocked by Gatekeeper: nothing removes the quarantine mark or says so but the node's log | No plugins are offered for download yet | `meshroom-core/src/plugins.rs` |
| Downloads cannot be resumed: a file whose download stopped or broke starts again | Not built yet | `meshroom-core/src/downloads.rs` |
| Keyable (animated) values and shapes are not edited in the node editor | Not built yet | `meshroom/src/inspector.rs` |
| No status or files tabs, and the statistics tab has no summary of all chunks (time, cumulated time). Charts have no "ALL" box to hide and show every line at once: the legend hides them one by one | Not built yet | `meshroom` |
| The home page has no plugin manager (the Downloads window lists plugins), no news of a newer release, no sponsors' logos and no recent templates; its logo is drawn still, not animated | Plugins are installed by hand; the release check needs network access, not yet discussed; the logos are upstream's to show; the animation is a GIF, which needs another decoder | `meshroom/src/home.rs` |
| On Windows the recent projects are not shared with upstream: they are kept in `%APPDATA%\AliceVision\Meshroom.ini`, in Qt's INI format | Upstream's `QSettings` uses the registry there: not read | `meshroom/src/recent.rs` |
| The 3D viewer reads no Alembic and shows no depth maps; of a mesh's materials it shows only the colour and its texture (no PBR, normal or roughness maps), of a PLY with several textures none, and images inside an FBX or as data URIs in a glTF are not read | Not built yet; `texturing` makes only a colour texture | `meshroom/src/scene.rs`, `meshroom/src/view3d.rs`, `av-mesh/src/colored.rs` |
| No text viewer: opening a node whose only outputs are text, such as `TracksBuilding`'s `tracksFile.json`, shows nothing | Not built yet | `meshroom/src/app.rs` |
| Shapes are only shown: they cannot be placed, moved or selected, the node editor has no shape editor to hide them, and survey points are not picked in 3D | Not built yet | `meshroom/src/shapes.rs` |
| Over a node's output images, features and shapes are not turned by an Exif orientation | Only the gallery's images have their metadata read | `meshroom/src/app.rs` |
| The 2D viewer shows no histogram, waveform or vector scope, no HDR, lens-distortion, panorama, fisheye-circle, Phong or colour-checker view, and cannot compare images | Not built yet; most need QtAliceVision's readers ported | `meshroom/src/viewer2d.rs` |
| The image metadata shows GPS as coordinates and a link to OpenStreetMap, not upstream's embedded map; only the gallery's own images have metadata | A map needs a tile crate and network access, not yet discussed; node outputs' headers are not read | `meshroom/src/viewer2d.rs` |
| The sequence player plays the gallery's images only, not a node's sequence outputs, and has no fetch, cache settings or sync options | Not built yet | `meshroom/src/viewer2d.rs` |
| The gallery has no list layout, search, view IDs, context menu, intrinsics table or SfMTransform centre badge, and cannot add or remove images | Not built yet | `meshroom/src/gallery.rs` |
| Thumbnails are made from the whole decoded image and kept in memory only; upstream keeps them on disk | Decoding JPEG at a reduced size needs another decoder | `meshroom/src/images.rs` |
| Images whose files change are only read again on F5 | Files are not watched | `meshroom` |
| Windows packages built with llvm-mingw do not contain the notices of its runtime (mingw-w64, compiler-rt, libunwind), which is linked in | The bundler collects those of crates only | `tools/bundler/src/licenses.rs` |
| System fonts were only seen on macOS and Linux; the Windows code was type-checked | No Windows machine here | `meshroom/src/fonts.rs` |
| File dialogs are not children of the window: an overlay keeps the window from being used meanwhile. On Linux they need an XDG desktop portal; without one, none opens | `rfd` runs on a thread of its own, which cannot hold the window's handle; GTK is left out | `meshroom/src/dialogs.rs` |
| `--import`, `--importRecursive`, `--save`, `--new`, `--latest`, `--output`, `--submitLabel` and `--env-help` are refused | Not built yet | `meshroom/src/cli.rs` |
| A node being computed by another program is not followed: press F5 | Not built yet | `meshroom` |
| `SketchfabUpload`, which is Python code upstream, cannot run: a computation that needs it is refused | Uploading needs network access, not yet discussed | `meshroom-core/src/process.rs` |
| `SfMFilter`'s `match()` takes the `regex` crate's syntax, which lacks Python's look-around and back-references | The `regex` crate in place of Python's `re` | `meshroom-core/src/filter.rs` |
| Nodes of another major version than here are reported, not opened | Upstream's compatibility mode is not ported | `meshroom-core/src/evaluate.rs` |
| Dynamic outputs have no value, and computing writes no values file for them | They are read from what a computation wrote | `meshroom-core` |
| Upstream's plugins do not load: their nodes are unknown, and their project data is kept | They are Python; ours have a format of their own ([plugins.md](plugins.md)) | `meshroom-core/src/plugins.rs` |
| Meshroom's own node types but `CopyFiles` and `InputFile` (`Backdrop`, among others) are unknown too, as are those of other plugins (`MoGe`); AliceVision's pipelines use both | Only AliceVision's descriptions and those in the export's `OWN` list were exported | `meshroom-core/nodes` |
| A node linked to one of an unknown type gets no id, command line or attributes in the node editor | Its values depend on what that node gives | `meshroom-core/src/evaluate.rs` |

## Segmentation plugin

| Gap | Why | Where |
| --- | --- | --- |
| `ImageSegmentationSam3` takes no boxes (`positiveBoxes`, `negativeBoxes`, `splitBoxPrompt`, `bboxFolder`), and writes no file with the boxes it found | The ONNX export that the networks' code was generated from takes text only; Meshroom cannot draw shapes yet either | `plugins/segmentation` |
| `VideoSegmentationSam3` takes no clicks and boxes (`positiveClicks`, `negativeClicks`, `boxPrompt`) and writes no Cryptomatte (`outputCryptomatte`) | Text is all that the templates need; Meshroom cannot draw shapes yet | `plugins/segmentation/src/video_program.rs` |
| Its colored masks have no gaps closed between things (`enableBonding`), only the plain ones | They are for looking at | `plugins/segmentation/src/video_program.rs` |
| It keeps the masks of all images in memory until the end, some 10 to 100 KB for each thing in each image | What turns out to be nothing is removed from earlier images too, and both directions are combined | `plugins/segmentation/src/video.rs` |
| They only run on a GPU: there is no `useGpu` | On a CPU an image would take minutes | `plugins/segmentation/src/sam3.rs` |
| They have only run on an Apple M4 Pro, with Metal. For Windows and Linux, with Vulkan, the code was type-checked, nothing more | No such machine here | `plugins/neural/src/gpu.rs` |
| mrSegmentation's other nodes (`VideoSegmentationSam3Text`, `VideoSegmentationSam3Boxes`, `MaskMerging`, BiRefNet, detection and more) are missing | Not looked at; `burn` ran BiRefNet in a trial | `plugins/segmentation` |

## Depth estimation plugin

| Gap | Why | Where |
| --- | --- | --- |
| mrDepthEstimation's nodes `DepthEstimation` and `MoGe` are missing. In Meshroom's template for camera tracking with depth, `DepthAnything3` takes the place of `MoGe` | MoGe's weights are for non-commercial use only; Video Depth Anything was not looked at | `plugins/depth` |
| Each image is estimated on its own, so depths flicker in films | The model knows single images only | `plugins/depth/src/network.rs` |
| It only runs on a GPU, and has only run on an Apple M4 Pro, with Metal | As the segmentation plugin | `plugins/neural/src/gpu.rs` |

## Depth map filling plugin

| Gap | Why | Where |
| --- | --- | --- |
| All images are fitted at once, in memory, so it cannot be split over machines | They depend on each other; only small maps are kept | `plugins/depth-fill/src/fill.rs` |
| Tried on two sets of photos only | No others with plain surfaces at hand | `plugins/depth-fill` |

## Scene preview plugin

| Gap | Why | Where |
| --- | --- | --- |
| Drawing a mesh needs Blender installed; the landmarks are drawn without it | Decided: Blender is not included | `plugins/scene-preview` |
| A mesh is not drawn on photos of cameras that are not pinholes; they are written as they are, with a warning | Blender renders flat pictures | `plugins/scene-preview/src/overlay.rs` |
| Tried with Blender 5.2 on macOS only | No other here | `plugins/scene-preview/src/blender.rs` |
| Without a masks folder nothing is masked; upstream takes the photos' transparency | Photos have none | `plugins/scene-preview/src/program.rs` |

## depthMapEstimation, depthMapFiltering

| Gap | Why | Where |
| --- | --- | --- |
| `depthMapFiltering` has one CPU path; its normal maps use the GPU kernel (and `--backend`) | Not worth a GPU path | `depth_map_filtering.rs` |
| No custom patch patterns | Not on by default | `similarity.rs` |
| Not ported: custom patch patterns (`--sgmUseCustomPatchPattern`, `--refineUseCustomPatchPattern`), a scale that is not a power of two, `--sgmScale` and `--refineScale` both above 1, the intermediate exports but the depth, similarity and pixel size maps of the steps (`_sgm`, `_sgmUpscaled`, `_refinedFused`), the tile pattern. One GPU only | Not on by default | `depth_map_estimation.rs` |
| Depth map headers lack what OpenImageIO adds itself: a `capDate` of now for a view without `DateTime`, and `colorInteropID` | Nothing reads them | `av-image/src/write.rs` |
| The pyramid's first level is not blurred and downscaled, as upstream does when the scales of semi-global matching and refinement are both above 1 | Not on by default | `pyramid.rs` |
| Depth map images must be linear EXR, as `prepareDenseScene` writes them | No other format or color space is converted to linear | `av-image/src/linear.rs` |
| Half-precision math is matched to upstream's CPU build for the pyramid; the similarity volume still differs in 2 % of values | Unexplained | `similarity.rs` |
| Vulkan has run only through KosmicKrisp on an Apple M4 Pro (macOS, `--features vulkan`), where it finds depth maps of the same quality as Metal's, but not the same values (see `design.md`). On Windows the Vulkan device of an NVIDIA GTX 960 is created (a user's log), but the depth map run has not been seen to finish; on Linux no backend has run, and CUDA and ROCm compile at best: nothing is compared there | No such hardware here | `av-depthmap/src/backend.rs` |
| CUDA and ROCm (`--features cuda,rocm`) cannot be cross-compiled, so a default build has Vulkan only on Linux and Windows (`cargo check` passes for x86_64 and aarch64 Linux and for Windows). A build with them has not been tried either | CubeCL's CUDA and HIP runtimes link an LLVM that its build script downloads for the machine doing the building | `av-depthmap/Cargo.toml`, `av-gpu` |
| Vulkan on macOS is opt-in: building needs the Vulkan SDK (`VULKAN_SDK`), running needs the loader found (`DYLD_FALLBACK_LIBRARY_PATH=/usr/local/lib`) | `cubecl-wgpu`'s build script wants the SDK on macOS; Metal is the default there | `av-depthmap/Cargo.toml` |
| Several GPUs and runtimes at once (`--backend rocm vulkan:Arc`, `--nbGPUs`, default all) are used, each card once, but only a one-GPU machine has run it: three workers sharing one device gave the same output as one, and the Metal/KosmicKrisp pair was told apart by name. Untested: PCI addresses, LUIDs, which devices Vulkan, CUDA and ROCm list, and a card reached by two runtimes with keys | No multi-GPU hardware here | `av-depthmap/src/gpu.rs`, `programs/mod.rs` (`on_gpus`) |
| Two identical cards without any key in common, linked by more runtimes than another, count as one | Only the name is left to tell them apart | `av-depthmap/src/gpu.rs` |
| Vulkan on macOS needs `DYLD_FALLBACK_LIBRARY_PATH`, which macOS drops when a program is started through `/bin/bash` or `/bin/sh` | wgpu loads the loader by name; the program would have to load it by path | `av-depthmap` |

## meshing

| Gap | Why | Where |
| --- | --- | --- |
| `--exportDebugTetrahedralization` is ignored; `--partitioning auto` fails as upstream's; smoothing (`meshEnergyOpt`) is off and has no option, as upstream | Not on by default | `programs/meshing.rs` |
| The Delaunay triangulation (`axiolid-tetrahedralize`) uses one thread: 100 000 points take 0.4 s, 1 million 4 s. The six views of Monstree take 0.1 s | Parallel code would mean vendoring the crate | `av-fusecut/src/tetra.rs` |
| The mesh has no colours | Upstream's meshing has none either (see quirks) | `av-mesh/src/clean.rs` |

## LiDAR

`importE57`, `lidarMeshing`, `lidarDecimating` and `lidarMerging`.

| Gap | Why | Where |
| --- | --- | --- |
| Not compared with upstream | The baseline has no E57Format, and its dependencies are not rebuilt | `programs/import_e57.rs` |
| Scans far from the origin, as in national grids (millions of metres), lose precision in the mesh | OBJ files are written in single precision, as upstream's | `av-mesh/src/clean.rs` |
| Clouds merged from several scans, without the scanner's places, are read with a warning, but make bad surfaces; so do the exports of most phone apps | The surface is found by the lines from the scanner to its points | `av-ingest/src/scans.rs` |
| Where regions reach into each other (0.2 m), the surface is there twice, as upstream's | They are meshed on their own, and only the same points are joined | `av-fusecut/src/scans.rs` |

## intrinsicsTransforming

| Gap | Why | Where |
| --- | --- | --- |
| `--type equidistant` fails, as upstream's | Upstream has no conversion to it | `programs/intrinsics_transforming.rs` |
| A camera that is not a pinhole, with `--type pinhole`, is only tested against unit tests | The test scene has pinhole cameras only | `programs/intrinsics_transforming.rs` |

## exportImages

| Gap | Why | Where |
| --- | --- | --- |
| jpg, png and tif files have no metadata, and are not compared with upstream's | `image` writes none; no baseline where they were ported | `av-image/src/write.rs` (`write_rgba`) |
| The image orientation and colour profile are not applied, as upstream | | `av-image/src/rgba.rs` |
| `colorInteropID` is not in the written files | See the quirk: it is wrong for linear data | `av-image/src/write.rs` |
| The options other than the defaults, the scale target, `--exportFullROD` and `--evCorrection` are untested against upstream: masks, naming modes other than `viewid`, range chunks, `--storageDataType` float and auto | Time | `programs/export_images.rs` |

## imageProcessing

| Gap | Why | Where |
| --- | --- | --- |
| RAW images are read only with the camera's white balance: other values of `--rawColorInterpretation` and `--applyDcpMetadata` are refused, `--highlightMode` is ignored with a warning, `--demosaicingAlgo` without | Color profiles (DCP) are not ported; `av-image` has one way to demosaic each kind of sensor | `programs/image_processing.rs`, `av-image/src/raw.rs` |
| Vignetting and chromatic aberration are corrected only if the metadata have the parameters, which only upstream's `cameraInit` writes | Lens profiles (LCP) are not ported, see `cameraInit` | `av-imageproc/src/lib.rs` |
| jpg, png and tif files have no metadata, so nothing in them says that `--outputColorSpace` was not the usual one | See `exportImages` | `av-image/src/output.rs` |
| Only exr, jpg, png and tif can be written; an image in another format needs `--extension` | Meshroom offers no others | `av-image/src/output.rs` |
| `--exrCompressionLevel` has no effect on zip and zips (that on dwaa and dwab has); it only changes the size | The `exr` crate has one level | `av-image/src/strips.rs` |
| The filters, resizing and turning are compared with OpenImageIO 3.2 and OpenCV 5.1 themselves, not with a run of upstream. Undistortion, vignetting, chromatic aberration and `--rawAutoBright` are only tested on their own | No baseline where it was ported | `baseline/compare_filters.py` |

## colorCheckerDetection and colorCheckerCorrection

| Gap | Why | Where |
| --- | --- | --- |
| The neural network in `--modelFolder` is not used, with a warning; charts are looked for without | It is a TensorFlow model, a separate download upstream ([ColorchartDetectionModel](https://gitlab.com/alicevision/ColorchartDetectionModel)), that only narrows down where to look | `programs/color_checker_detection.rs` |
| `--debug` draws the outlines (SVG and JPG), but writes no masks of the patches | The outlines show the same | `programs/color_checker_detection.rs` |
| RAW images are read only with the camera's white balance, whatever the scene says | See `imageProcessing` | `av-image/src/raw.rs` |
| Compared with OpenCV 5.1 itself, not with a run of upstream; one real photo of a classic chart, none of the others | No baseline where it was ported, no more photos | `baseline/compare_color_checkers.py` |

## meshFiltering

| Gap | Why | Where |
| --- | --- | --- |
| FBX is read only as binary 7.4/7.5 (not ASCII FBX or older versions), glTF buffers must be files or the GLB chunk (no data URIs), node transforms are ignored as upstream does, and programs drop normals, colours and texture coordinates of input meshes (only the 3D viewer takes the colours, `ColoredMesh`) | `fbxcel-dom` is binary-only; upstream's Assimp reads many more formats than Meshroom produces | `av-mesh/src/formats/` |
| The OBJ reader keeps positions only (no normals, texture coordinates, materials or colours), joins all objects into one and splits polygons as a fan | Meshing's output has none; texturing will need them | `av-mesh/src/filtering.rs` |

## texturing

| Gap | Why | Where |
| --- | --- | --- |
| `--unwrapMethod LSCM` and `ABF` are both done by `uvunwrap` (least-squares conformal flattening, charts cut by its own rules, packed into pages), so the UVs differ from Geogram's and ABF has no angle-based flattening of its own; `--visibilityRemappingMethod MeshItself` is not ported | Geogram is C++; `uvunwrap` was the better of two pure-Rust candidates (0.45 s, 66 % fill, L2 stretch 1.000 on Monstree, against foil's 2.5 s, 59 %, 1.008). It brings a second `faer` (0.22) into the build | `av-mesh/src/unwrap.rs`, `programs/texturing.rs` |
| Input meshes with texture coordinates are refused (OBJ + MTL, glTF, GLB, FBX, STL and PLY are written) | Meshroom's graph uses OBJ and a mesh without UVs | `av-mesh/src/textured.rs` |
| Normal, height and displacement maps are refused; `--normalsFolder` and `--inputRefMesh`, which upstream reads only for them, are ignored (Meshroom passes them empty) | Not in the Meshroom template | `programs/texturing.rs` |
| Textures are written as exr, png or jpg, not tif | Time | `av-mesh/src/texturing.rs` |
| `--visibilityRemappingMethod Push` and `PullPush` give other charts than upstream's where a reference point lies on a mesh point (95 charts against 93 on Monstree) | Upstream's nearest triangle on a tie is the one Geogram's tree meets first | `av-mesh/src/visibility.rs`, `av-mesh/src/bvh.rs` |
| About 7 % of the texture values differ from upstream's in the Pull run (mean 3e-5, 4 000 of 200 million by more than 0.1); six triangles of a 74 000 have their texture coordinates moved by a chart's height | Upstream accumulates from several threads, so its own sums depend on the order; the six triangles are not understood | `av-mesh/src/texturing.rs`, `av-mesh/src/uvatlas.rs` |
| Peak memory is 4.9 GB at `--textureSide 8192` (upstream 4.7 GB); at 4096 the port uses more than upstream (3.4 against 1.9 GB) | The accumulators of every band are in memory at once | `av-mesh/src/texturing.rs` |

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
