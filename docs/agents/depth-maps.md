# Depth maps

`av-depthmap` ports upstream's `depthMap` library with kernels written in Rust with [CubeCL](https://github.com/tracel-ai/cubecl), on its native Metal backend (`metal-native`; its `metal` feature goes through wgpu), which turns fast math off. It has the normal map, semi-global matching and the refinement. `aliceVision_depthMapEstimation` runs the last two; its maps and their headers are upstream's (`av-mvs/src/maps.rs`), and `depthMapFiltering` and upstream's `meshing` read them.

## The normal map

- On Monstree's six views at an eighth of the resolution, it has normals on the same 515,854 pixels as upstream's CPU build, 99 % within 0.017 degrees. 99 are reversed, all of planes seen edge-on.
- A 504x378 map takes about 2 ms after the kernel's first compilation (170 ms).
- Metal has no `f64`, so the plane fit sums in `f32` around the centre point; upstream's `double` sums and the same change in `f32` agree on the CPU.

## Semi-global matching

The similarity volume is where the time goes. One Monstree view against five others, 252x189 pixels by 201 depths:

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

## Refinement

`av-depthmap/src/refine.rs` ports upstream's `Refine`: SGM's depth and thickness map (the thickness smoothed on the CPU) is upscaled to one value per pixel of the refine scale; 31 depths a step apart around each are compared with up to four views into a volume of half-precision sums; a sliding Gaussian window over that, tried 10 times finer than the steps, picks the depth; and 100 iterations pull each depth between the fine depth, SGM's depth and its neighbours', depending on how bent the surface is and how much the image varies. Each iteration reads the last one's depths (upstream's SYCL port updates in place, see [upstream-quirks.md](upstream-quirks.md)). The window's weights are a table, as they depend only on the distance in samples; that gives the same values as computing them for every pixel and is 300 times fewer `exp`s. The volume is added to view by view in single precision and stored in half, as upstream does.

Against upstream's CPU build on Monstree's six views at `--downscale 8` (`compare_depth_maps.py --upstream tmp/compare_depth/mini6/sgm_cpu`):

- The upscaled depths and the sizes of the steps agree wherever SGM's depths do: on the first view, on no pixel where they are equal does a step differ by more than 1 %.
- The refined and fused depths differ by more than 1 % on 1.3 to 3.8 % of pixels (SGM's: 2.0 to 4.3 %), and 17 to 43 % of them are the same to the last digit. On 158,860 of the first view's pixels both agree to 5 digits, which is where the optimisation was compared.
- After one iteration the optimised depths are mostly those of upstream's, the same clamped step; the similarities are not, as the energies reach nearly 90 degrees and depend on whether the neighbours have moved. After 100 iterations 4.4 to 7.7 % of depths differ by more than 1 %.
- Neither is measurably better against the SfM points: 87.76 % within 1 % for both, 73.6 % against 74.0 % within 0.3 % (final), 88.6 % and 75.9 % for both before the optimisation. With tiles of 256x256 and a padding of 32: 86.2 % against 86.4 %, 88.9 % against 88.6 %.
- `--refineInterpolateMiddleDepth` was checked on the upscaled maps (without refining): depths differ by more than 1 % on 7.3 % of pixels, steps on 2.4 %.
- The six views take 4.1 s with the images cached (0.78 GB resident at the peak); upstream's CPU build takes 82 to 133 s for one. At the default settings one 2016x1512 view takes 6.1 s, of which semi-global matching is 3.2 s, with a peak memory footprint of 1.34 GB; upstream's Metal build takes 13.9 s and 3.26 GB (1.09 GB against 1.19 GB resident).

## Filtering

`aliceVision_depthMapFiltering` (`av-mvs/src/filter.rs`, `programs/depth_map_filtering.rs`) ports `Fuser::filterGroups` and `filterDepthMaps` on the CPU: each depth of the ten nearest views is placed in 3D and projected into the view, and the views whose depth lands within `pixToleranceFactor` pixel sizes of the view's own count; the count (`_nmodMap.png`) then decides which depths stay and which weak similarities become strong. `Cameras::load_depth_maps` takes the cameras from the maps' headers (`AliceVision:downscale`, `P`); `--computeNormalMaps` runs the GPU normal map kernel on the result.

- Upstream does not clear its counts between views (`upstream-quirks.md`). With that put back for a test, the port's depth, similarity and count maps are equal to upstream's on Monstree's six views except for 0.5 % of one view's counts. The same holds with `--pixSizeBall 1 --pixSizeBallWithLowSimilarity 2 --minNumOfConsistentCams 4 --rangeStart 1 --rangeSize 2`; the normal maps of that run are those of the kernel, which equals upstream's on upstream's own depths.
- It takes 0.13 s with warm caches (40 MB resident) for the six views, against 2.9 s (136 MB) for upstream's.

`python3 -I baseline/compare_depth_filtering.py <port folder> <upstream folder>` compares the two folders' depth, similarity and count maps and headers.

## GPU backends

`av_depthmap::client(Backend)` picks the runtime: `Auto` takes the first of CUDA, ROCm, Metal and Vulkan that has a device (CubeCL's `Device::cuda(0)` and so on say "not linked" or "no such device" without a driver, which is how a machine with another vendor's GPU falls through to Vulkan). `--backend` of `depthMapEstimation` and `depthMapFiltering` sets it, by name or as upstream's 0 (CUDA) and 1 (here: auto). A runtime the build does not link is an error that names the Cargo feature.

Linux and Windows always link Vulkan (the portable runtime, pure Rust through wgpu, so it cross-compiles); macOS always links `metal-native`. `--features vulkan` adds Vulkan on macOS, through KosmicKrisp. `--features cuda,rocm` add the vendors' runtimes on Linux and Windows: they bring a bundled LLVM that CubeCL's build script downloads for the building machine, so they do not cross-compile. `av-gpu` carries the features, since a feature cannot depend on the target.

### Several GPUs, and which

`--backend` takes one or more values (`--backend rocm vulkan:Arc`, or the option repeated); each is a runtime, or a runtime and its devices (`runtime:device,device`). A device is its PCI address (`0000:03:00.0`, the same through every runtime and kept over restarts: CubeCL reads it from CUDA, HIP and Vulkan's `VK_EXT_pci_bus_info`), the index its runtime lists it at, or a part of its name (case-insensitive). The start of a run logs every GPU it uses with these, and a device that matches nothing is an error that lists what the runtime has. A runtime alone means all its devices, except that Vulkan leaves out integrated GPUs and software rasterizers where there is a discrete GPU. `auto` (the default) is every runtime the build links, CUDA, ROCm, Metal, then Vulkan, so an AMD GPU can run on ROCm while an Intel one runs on Vulkan. `--nbGPUs` (0 is all) cuts the list. 0 is CUDA and 1 is auto, as upstream's numbers.

A card is used once. Each device reports who it is (`DeviceIdentity` in CubeCL): PCI address (Linux), adapter LUID (Windows), registry id (macOS). Two devices with such a key in common are the same card if the keys are equal. Where they have none in common, the same name has to do. That is what KosmicKrisp and Metal need: on this Mac KosmicKrisp reports no key (only the vendor), Metal only the registry id, and both say `Apple M4 Pro`. So `--backend metal vulkan` and `auto` use the one GPU once and log "Used once: Apple M4 Pro (vulkan 0) is the same card as Apple M4 Pro (metal 0)". The first runtime to name a card keeps it. Two identical cards without any key, one runtime linking more of them than another, would lose one: not seen.

The devices are used by `on_gpus` in `programs/mod.rs`, one thread each. Upstream gives each device one contiguous share of the views, fixed in advance; here a thread takes a run of neighbouring views (a quarter of its fair share) and then the next run, so that a slower GPU is not waited for, and the views it takes still share their images. Each thread keeps its own pyramids, so a view's neighbours are uploaded once per GPU. The first error stops the others after their current view. With different GPUs, which one computes a view changes from run to run, and so do the values a little (see the Vulkan notes below on half precision). In `depthMapFiltering` only `--computeNormalMaps` uses the GPUs; upstream has no `--nbGPUs` there and uses all, which is the default here too.

On the one-GPU Mac, three workers sharing the Metal device gave the same maps as one worker, in 5.9 s against 3.8 s and with 1.9 GB against 0.84 GB: the threads work, but a device does not speed up for a second thread, as expected.

`cargo run --release -p av-depthmap --example gpu_devices` lists the devices as `--backend` can name them.

### Vulkan on the Mac (KosmicKrisp)

Run on an M4 Pro with the LunarG SDK 1.4.370.0 (KosmicKrisp, Vulkan 1.4 on Metal 4; MoltenVK is deprecated). Build with `VULKAN_SDK=~/VulkanSDK/1.4.370.0/macOS cargo build --release -p alicevision --features vulkan`; run with `DYLD_FALLBACK_LIBRARY_PATH=/usr/local/lib` (the loader the SDK installer puts there; macOS drops `DYLD_*` variables when a program starts through `/bin/bash` or `/bin/sh`, so a script or a Meshroom node that launches the program does not pass it on, and the run then finds no Vulkan device) and `VK_DRIVER_FILES=$VULKAN_SDK/share/vulkan/icd.d/libkosmickrisp_icd.json` so that MoltenVK is not taken. `cargo run -p av-depthmap --example gpu_devices` lists what each backend finds. Tests run on another backend with `AV_TEST_BACKEND=vulkan cargo test -p av-depthmap`.

- Vulkan allows 65,535 cubes along one dimension of a dispatch, CUDA and Metal far more. The one-dimensional kernel (`fill_kernel`) therefore spreads its cubes over two dimensions when needed and reads `ABSOLUTE_POS`. The other launches are two- or three-dimensional and small.
- The six views of the Monstree mini set at downscale 8: 3.4 s and 1.10 GB through Vulkan, 3.8 s and 0.84 GB through Metal (warm). Metal gives the same values on every run.
- The depth maps are of the same quality (against the SfM points of a view: depth/distance median 0.99995 for both, 96.6 % against 96.5 % within 1 %), but not equal value for value: about half the values differ and about a fifth by more than 1e-3, because SGM's argmin turns small differences into other plateaus. The pyramid's levels differ from the CPU filter by up to 0.5 on the 0..255 scale, where Metal's are bit for bit equal. The pyramid test allows 1.0 on a runtime other than Metal; the other nine tests pass exactly.
- The cause is not known. CubeCL does not turn fast math on for Vulkan: `supports_fp_fast_math` is set when the device has `shaderFloatControls2` (KosmicKrisp has), but neither CubeCL's SPIR-V compiler (0.11.4 and 0.12.0-pre.3) nor the `#[cube(fast_math = ..)]` attribute produces any fast-math flag or `NoContraction` decoration for it. So the half-precision differences come from KosmicKrisp's own compilation of the SPIR-V (Apple's compiler fuses and reorders unless told not to, which `metal-native` does explicitly), or from an operation CubeCL lowers differently. Finding out needs a kernel-by-kernel comparison; not done.

## CubeCL on Metal

Three things changed results without any error, and are worked around:

- CubeCL fuses every `a * b + c` into an `fma` in its own optimisation pass, whatever the math mode, and has no switch for it. Upstream's CPU build fuses single-precision math as its compiler sees fit, but rounds every half-precision operation. A product that must stay one is computed through `f32` casts (`product` in `pyramid.rs`), which rounds the same.
- A half-precision division by a constant is not rounded correctly: one in six results was one step low. A divisor that comes in at runtime is exact, as are single-precision divisions.
- Looking up two pyramid levels with two loops in one kernel gave the second a wrong offset, although the generated Metal reads correctly; presumably Apple's compiler. The second is now taken as one step from the first.

`#[comptime]` fixes a value when the kernel is compiled. It pays where it lets the kernel skip work: sampling one level instead of two made the similarity volume a quarter faster (a runtime branch did as well). Unrolling its patch loops made it up to twice slower and its compilation take 9 s. For the pyramid's filter, comptime weights and unrolling made no measurable difference to a 4032x3024 image's 4 to 6 ms; the weights stay comptime so that they are the host's, bit for bit.

The reference is upstream's SYCL backend on the CPU (`baseline/build_sycl.sh omp`). Its Metal build needs the patch `0007`, for a misplaced parenthesis in upstream's path averaging.

```sh
cargo run --release -p av-depthmap --example compare_normals -- <folder of upstream depth and normal maps>
cargo run --release -p av-depthmap --example compare_volume -- <folder written with ALICEVISION_SGM_DUMP>
cargo run --release -p av-depthmap --example compare_pyramid -- <dense image> <dumped .mipmap> <downscale>
cargo run --release -p av-depthmap --example compare_sgm -- <scene> <images folder> <dump folder> <view id>
python3 -I baseline/compare_depth_maps.py   # the program against upstream's, pixels and headers
```
