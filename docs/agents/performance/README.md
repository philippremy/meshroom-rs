# Speed-ups

Proposals, none of them built. The [short version](../../performance.md) is for people. Rule: what runs on the CPU must give the same bits, whatever the number of threads. The GPU may differ by rounding, no more than upstream does against itself.

| Page | About |
| --- | --- |
| This one | the order, where the time goes, resection, descriptor search on the GPU, a GPU crate |
| [geometry.md](geometry.md) | features, matching, reconstruction, calibration, optical flow |
| [images.md](images.md) | images, scene files, HDR, panoramas, video frames |
| [dense.md](dense.md) | depth maps, meshing, texturing, scans, networks, stages suited for CubeCL |
| [meshroom.md](meshroom.md) | Meshroom, its engine, writing USD layers, the start of programs |

Each finding says what is measured and what is estimated. Prototypes compare their results with the present code's in one run. They are in `tmp/analysis/performance` (`1-work`, `2-work`, `3-work`, `acransac`, `gpu-crate`), which git ignores: copy what is to be built before cleaning `tmp`.

**Limits of the measurements.** One M4 Pro; nothing on x86, Linux, Windows or a large graphics card. Changes were measured one by one, never together in the real programs, so times of whole programs are estimates. Large scenes are copies of a small one. What was not read is at the end of each page.

## Order

By gain for the effort. All of these keep every bit.

| | What | Gain | Effort | Page |
| --- | --- | --- | --- | --- |
| 1 | Resection: samples side by side, errors vectorised | `sfmExpanding` 40 to about 11 s | small | 1 below |
| 2 | USD layers written through a buffer | 0.8 s a scene of 41 photos, over a minute at 3,000 | three lines | [meshroom.md](meshroom.md), 1 |
| 3 | USD prims made with `define_all` | 8,000 views 6.4 to 0.8 s a scene | small | [images.md](images.md) |
| 4 | Kd forest, fundamental matrix over plain fields | `featureMatching` 44 to about 24 s | small | [geometry.md](geometry.md) |
| 5 | SIFT and DSP-SIFT loops vectorised | a photo 1.4 to 1.8 times | small | [geometry.md](geometry.md) |
| 6 | Color conversion in parallel, sampling, resizing | `exportImages` 1.4 times; texturing, panoramas, HDR too | small | [images.md](images.md) |
| 7 | Mesh cleaning, weights of the faces | cleaning 65 times and more; both 0.7 of `meshing`'s 3.5 s | small | [dense.md](dense.md) |
| 8 | Blending panoramas | a part 7 to 12 times | medium | [images.md](images.md) |
| 9 | Growing checkerboards with a grid | 12 textured photos 112 to about 20 s | small | [geometry.md](geometry.md) |
| 10 | Large scenes: filters and counts around the solver, Cholesky, choosing views, finding images | hours at 10,000 photos | small to medium | [geometry.md](geometry.md), [dense.md](dense.md), [meshroom.md](meshroom.md), 3 |
| 11 | Meshroom's window: counting views | half a second at each change with 10,000 photos | small | [meshroom.md](meshroom.md), 2 |
| 12 | Reading ahead and writing behind (depth maps, texturing, networks) | estimated: depth maps 1.2 times at `--downscale 4`, below 1.1 at 2; texturing 1.25; depth network 1.3 to 1.6 | small to medium | [dense.md](dense.md) |

Then the smaller ones of each page, and the GPU crate with the next kernel.

## Decided

- **One edge for two in the surface's graph** ([dense.md](dense.md), "Not exact"): the maximum flow 2.2 to 2.4 times faster. No cell differs in 17 graphs. Rounding could move one in theory; the user accepts that.
- **`zlib-rs` through `flate2` as a direct dependency** ([images.md](images.md)): EXR files written faster, same pixels, other bytes; `exportImages` about 1.1 times. The user agrees; both are in the build already, through `png`.

Still open:

- **GPU kernels that differ by rounding**: the similarity's patch ([dense.md](dense.md)) and the optical flow ([geometry.md](geometry.md)); neither was measured.

## Where the time goes

M4 Pro, 12 cores, release build, 41 photos of Monstree; meshing and texturing on 6 of them. Other work was running beside it, so these are rough.

| Program | Seconds | Cores used | |
| --- | --- | --- | --- |
| `featureMatching` | 44.4 | 11.1 | descriptors 24.7, fundamental matrix 19.7 |
| `sfmExpanding` | 39.8 | 2.0 | resection 30.5, bundle adjustment 7.6, filters 1.0 |
| `exportImages` | 18.9 | 9.1 | |
| `featureExtraction` | 14.4 | 10.2 | |
| `texturing` | 4.7 | 6.4 | downscaling and writing PNG 1.3 on few cores |
| `meshing` | 3.5 | 2.5 | maximum flow 1.1 on one thread |
| `relativePoseEstimating` | 3.3 | 11.4 | |
| `sfmTriangulating` | 1.5 | 3.7 | |
| `sfmColorizing` | 1.2 | 2.1 | |

`depthMapEstimation` on 6 views: 19.6 s at `--downscale 4`, 47.2 s at 2. About 2 s of each start pass while kernels are compiled.

## 1. Resection: samples judged side by side

- **Now:** `av-sfm/src/expand.rs` adds one view at a time until 30 have a pose, so its `par_iter` over views has one item. Each calls `acransac` (`av-robust/src/acransac.rs`), a serial loop of some 5,000 samples with up to 4 models each. 99 % of that is computing errors.
- **Proposal, in two parts that work alone or together:**
  1. *Samples ahead.* The samples depend on the generator and on the present inliers, which change only when a better model is found. So: draw a batch with the present inliers, judge it with `par_chunks(..).map_init(..).find_first(..)`, take the first better model, throw away what comes after it, and set the generator back to where the serial loop would have it (keep a clone from before the batch and draw again as many as count). The batch starts at 1, grows 4 times up to 256, and falls to 8 after a better model.
  2. *A loop that can be vectorised.* `PoseKernel` (`av-sfm/src/resection.rs`) computes errors one by one through `Intrinsic::project_ideal`, with a `match` on the projection for each point. Overriding `Kernel::errors` for pinhole cameras, with the products written out in the same order and `scale` and `principal_point()` taken before the loop, lets the compiler compute several points at once.
- **Measured** with the real kernel, on all 41 views against the finished scene (more points than in a real run):

  | | One thread | Samples ahead |
  | --- | --- | --- |
  | Errors as now | 84.1 s | 11.3 s |
  | Errors vectorised | 26.2 s | 3.9 s |

  For `sfmExpanding` that means about 11 s instead of 40 (estimated).
- **Same numbers:** inliers, bits of the model and threshold were equal in all 41 views for each of the three new forms; for the first, the generator's next number too. The prototype covers infinite precision only (the default). With a bound, the loop must stay serial until `contrario` is set.
- **Costs:** about 60 lines, `K: Sync` and `K::Model: Send + Sync`. Where many pairs are estimated in parallel already (`featureMatching`, `relativePoseEstimating`), the first part gains little; keep the serial form for them.
- **Test:** serial against parallel on random data for each kernel, comparing bits and the generator; whole scenes before and after. x86 was not measured.
- **Effort:** small. **Verdict:** do it.

## 2. Exact descriptor search on the GPU

- SIFT descriptors are bytes, so every sum of 128 products is a whole number below 2^24, which `f32` holds exactly in any order, fused or not. The GPU's result is the CPU's, not only close to it. All distances and indices of 28 pairs of images (20,000 descriptors each) were equal.
- **Measured**, for the 28 pairs: CPU (`search/exact.rs`, dot product instructions, 12 threads) 1.7 to 2.0 s; GPU 10.9 s with descriptors as `f32`, 4.5 s as bytes with squared lengths worked out before. By its arithmetic alone this GPU would need about 0.4 s, which no kernel reaches.
- **Verdict:** not worth it on Apple's processors. A large card was not measured.

## 3. A GPU crate of our own

A prototype of about 110 lines, compiled against CubeCL 0.11.4 and run on Metal, with the search above as its user:

```rust
pub trait Element { type Scalar: CubeElement; /* .. */ }      // f32, u32, i32, u8, f16 and [T; N] of them
pub struct Buffer<T> { handle: Handle, len: usize, .. }       // the only unsafe code
impl<T: Element> Buffer<T> {
    pub fn upload(client: &Client, values: &[T]) -> Self;
    pub fn uninit(client: &Client, len: usize) -> Self;       // undefined until a kernel has written it
    pub fn arg(&self) -> BufferArg;                           // always with the right length
    pub fn read(&self, client: &Client) -> Result<Vec<T>, GpuError>;
}
pub fn tiles(width: u32, height: u32) -> (CubeCount, CubeDim);
pub fn linear(len: usize) -> (CubeCount, CubeDim);            // below Vulkan's 65,535 groups in each dimension
pub fn in_parts(client: &Client, all: Range<usize>, part: usize, launch: impl FnMut(Range<usize>)) -> Result<(), GpuError>;
```

- `Buffer<[f32; 4]>` is what a kernel sees as `&[Vector<f32, Const<4>>]`; `flat_arg` gives it as single values.
- No generics over the runtime: `Client` has none in this version.
- Uploads and launches return at once, so several can be started before the first is read. Only `read` waits.
- `read` gives an error where `read_one_unchecked` panics. A panic of the device's own thread is still passed on by CubeCL.
- Choosing a GPU, `--backend` and sharing work among GPUs would move here from `av-depthmap` and the programs. It must not depend on `burn`.
- **Verdict:** do it before the next kernel outside of depth maps.
