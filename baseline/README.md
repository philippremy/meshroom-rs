# Baseline build

Builds upstream AliceVision, following its `INSTALL_macOS.md`, as the reference for the port.

```sh
baseline/setup.sh                    # sources at the pinned commit, build tools
baseline/build.sh                    # configure, build, install
baseline/build.sh build install      # or single steps
baseline/build.sh test               # upstream's unit tests
baseline/build.sh alicevision        # recompile AliceVision only, leaving the dependencies alone
baseline/reference.sh                # run the pipeline on Monstree mini3 and mini6
baseline/reference_chain.sh          # then Meshroom's chain of programs, as far as ported
```

| What | Where |
| --- | --- |
| Upstream commit | `UPSTREAM_COMMIT` in `env.sh` (`develop`, 2026-12-16) |
| Sources | `tmp/upstream/AliceVision` |
| Build tree | `tmp/baseline/build` |
| Install prefix | `tmp/baseline/install` |
| Logs | `tmp/baseline/logs` |
| Reference outputs | `tmp/baseline/reference/<set>` |

`meshroom.sh` runs upstream Meshroom on this build (see [docs/agents/meshroom.md](../docs/agents/meshroom.md)).

`baseline/build_sycl.sh metal|omp|omp-float` also builds `depthMapEstimation` and `depthMapFiltering` with the SYCL backend: on the GPU, on the CPU as upstream wrote it, or on the CPU with the kernels in `float`. The CPU builds need `brew install adaptivecpp` and are slow: one Monstree view at the default settings had not finished after 12 minutes, but `--downscale 8 --maxTCams 1` takes under half a minute. Compare against the CPU build. Metal's depth maps were wrong until patch `0007`; with it, they are as good as the CPU's against the SfM points, though not identical to them.

With `ALICEVISION_SGM_DUMP=<folder>`, `depthMapEstimation` writes the inputs and results of the similarity volume and its optimisation there, for `av-depthmap`'s `compare_volume` example, and prints their times.

`baseline/setup_acpp_metal.sh` builds AdaptiveCpp's experimental Metal backend into `tmp/metal/acpp` (needs `brew install llvm@22 lld@22`). A kernel that uses `double` fails to compile when it is first run; the program prints an error, carries on and exits 0, so check its log.

## Needed on the machine

Xcode, CMake 3.30 or later but below 4.0, `uv` and network access. Homebrew is not needed: `setup.sh` puts Python 3.12 and `pkg-config` into `tmp/tools`. The other tools in upstream's list (autotools, gettext, Bison, NASM) are only needed by parts this configuration doesn't build.

## Isolation

`build.sh` runs with an empty environment and a throwaway `HOME`, and `isolation.cmake` applies to every CMake sub-project. Without it, this machine offers stale `~/.cmake/packages` entries and the image libraries inside `Mono.framework`.

## Configuration

Differences from upstream's defaults (see `build.sh`):

- Off: SWIG and its Python bindings (only Meshroom needs them), CUDA.
- On: ONNX Runtime, photometric stereo, tests, sensor database, vocabulary tree.
- Not built on macOS by `build.sh`: DepthMap and its programs (see `build_sycl.sh`), PopSift.

The deployment target is this machine's macOS version. Without it, Embree 4.4.1 compiles for macOS 10.7 (hard-coded in its `clang.cmake`) and fails against current TBB headers.

## Patches

- `0001-superbuild-embree-bundle-target.patch`: configuring fails in superbuild mode, because the `bundle` target asks for the file of `embree`, which there is the `ExternalProject` target. Affects packaging only, not the programs.
- `0002-sycl-allow-other-acpp-targets.patch`: upstream always sets `ACPP_TARGETS` to `generic`, which an AdaptiveCpp without its compiler plugin (Homebrew's) can't build.
- `0003-sycl-missing-includes.patch`: `<shared_mutex>` and `<numbers>` are missing from `depthMap_sycl`; Apple's libc++ doesn't pull them in.
- `0004-sycl-no-fp64.patch`: with `ALICEVISION_SYCL_NO_FP64`, the two kernels that use `double` use `float` (Metal has no `double`). The angle's input is clamped, and the plane fit sums around the centre point.
- `0005-sycl-prefer-gpu.patch`: with a CPU and one GPU, upstream takes whichever comes first, which was the CPU.
- `0006-sycl-dump-sgm.patch`: writes the inputs and results of the similarity volume and its optimisation when `ALICEVISION_SGM_DUMP` is set.
- `0007-sycl-path-average.patch`: the running average over the optimisation paths cast the sum to 8 bits before dividing, unlike CUDA. It made Metal's depth maps wrong.
- `acpp/0001-metal-safe-math.patch`: applied to AdaptiveCpp by `setup_acpp_metal.sh`; Metal's default fast math is turned off.

## Known upstream issues on macOS

Left unfixed in the baseline.

- **`cameraInit` merges intrinsics.** libc++ hashes a `double` to its raw bits, and `cameraInit/GroupingKey.cpp` truncates the combined hash to 32 bits, so focal lengths such as 24, 35, 50 and 70 mm get the same key. Three tests fail because of this: `cameraInit_builder`, `cameraInit_initializer` and `cameraInit_imagedb`. Two sub-cases of the last one also expect different error messages.
- **libtiff has no JPEG support.** The superbuild builds libtiff before libjpeg-turbo, so JPEG-compressed TIFFs can't be read.

## State on 2026-12-18

- Tests: 122 of 125 pass. The three failures are the `cameraInit` ones above.
- Reference run: all cameras are reconstructed in `mini3` (3 views, 7438 landmarks) and `mini6` (6 views, 8435 landmarks).
- Repeatability: `cameraInit`, features and matches are identical between runs. `incrementalSfM` is only repeatable with one thread, which `reference.sh` uses; with all threads, camera centres in `mini6` moved by 2e-4 in a scene 2.5 across. Only `bundle_adjustment.csv`, `sfm_log.html` and `stats.json` differ between runs, because they hold timings.

## Comparing results

```sh
cargo build --release -p alicevision -p 'av-*' --bins --examples
python3 -I baseline/compare_convert.py       # convertSfMFormat against upstream's
python3 -I baseline/compare_projection.py    # camera models, points to pixels and pixels to rays
python3 -I baseline/compare_derivatives.py   # their derivatives in bundle adjustment; needs no baseline
python3 -I baseline/compare_hdr.py           # every stage of the LdrToHdr programs; needs no baseline
python3 -I baseline/compare_panorama.py      # seams and blending of panoramas; needs no baseline
python3 -I baseline/compare_rotation_averaging.py  # panoramaEstimation's rotations; needs no baseline
baseline/versions.sh                             # writes the versions of upstream's programs, which a test compares with
python3 -I baseline/compare_checkerboards.py  # corners of checkerboards, against the release 3.4.0; needs no baseline
python3 -I baseline/compare_filters.py  # imageProcessing's filters, against OpenImageIO and OpenCV from PyPI; needs no baseline
python3 -I baseline/compare_color_checkers.py  # finding color checkers and correcting by them, against OpenCV from PyPI; needs no baseline
python3 -I baseline/compare_camera_init.py   # cameraInit against upstream's (uses macOS's sips)
python3 -I baseline/compare_decode.py        # decoded gray values (--full after a decoder upgrade)
python3 -I baseline/compare_sift.py          # every stage of the VLFeat port (--full: a whole photo too)
python3 -I baseline/compare_features.py      # featureExtraction against upstream's, feature by feature
python3 -I baseline/compare_image_matching.py  # imageMatching's pair files against upstream's
python3 -I baseline/compare_matching.py  # featureMatching against upstream's, option by option
python3 -I baseline/compare_tracks.py    # tracksBuilding against upstream's, track by track
python3 -I baseline/compare_relative_poses.py  # relativePoseEstimating, against upstream and against rounding
python3 -I baseline/compare_bootstrap.py       # sfmBootstrapping's choice of pair and first cloud
python3 -I baseline/compare_bundle_adjustment.py  # one bundle adjustment, iteration by iteration (see its head)
python3 -I baseline/compare_expanding.py         # sfmExpanding over several seeds (--set full: 41 views, about 6 min)
python3 -I baseline/compare_transform.py         # sfmTransform's methods and sfmColorizing's colors
python3 -I baseline/compare_depth_maps.py        # depthMapEstimation against the SYCL build (needs build_sycl.sh omp)
python3 -I baseline/compare_chain.py             # Meshroom's chain, upstream only and port only (--set mini6: 1 min)
```

The VLFeat port and the decoded gray values are bit-exact against this build; elsewhere exact equality should not be assumed: AppleClang fuses `a*b+c` into one instruction on arm64 and Rust doesn't, upstream tunes for the build machine's CPU, and OpenMP and randomised estimators can change the order of operations. Tolerances still have to be agreed.

For `meshroom-core`, `meshroom.sh export crates/meshroom-core/nodes` writes the node descriptions and `meshroom.sh reference crates/meshroom-core/tests/data` what upstream computes for them. Three nodes and six templates are those of the release 3.4.0, which are newer than the pinned commit's; `meshroom.sh setup` puts them together.
