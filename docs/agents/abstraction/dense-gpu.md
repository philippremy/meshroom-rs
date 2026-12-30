# Abstractions: dense reconstruction and the GPU

Part of the [analysis of abstractions](README.md), which says how the parts fit together and settles where two of them propose the same.

Crates `av-mvs`, `av-depthmap`, `av-gpu`, `av-mesh`, `av-fusecut`; plugins `depth-fill`, `neural`, `depth`, `segmentation`, `scene-preview`. Also read, because they drive these crates: the programs for depth maps, meshing, texturing and lidar meshing.

Nothing was built in the workspace. The Rust-side signatures of proposals 1, 7 and 8 compile and run as a standalone sketch with stand-ins for CubeCL's types. Kernel code (`#[cube]`) was not compiled. "Saves" is estimated from line ranges, removed minus added.

| # | Proposal | Lines saved | Lines moved | Verdict |
|---|---|---|---|---|
| 1 | `av-gpu` as our crate for GPU computing | about -25 (it adds) | about 950 | do it |
| 2 | One patch comparison for SGM and refinement | 70 | | do it, checked bit for bit |
| 3 | A view's depth map computed in `av-depthmap` | about 0 | 220 to 400 | do it |
| 4 | A surface from a point cloud in one call | 20 to 30 | | do it |
| 5 | FBX document with a small writer | 100 to 130 | | do it |
| 6 | One way to run a program | 45 here, about 300 in all | | do it |
| 7 | Edges of a mesh, one nearest neighbour index | 60 | | do it |
| 8 | One search for the next hit in ray marching | 35 | | do it |
| 9 | Map files of a view: one type for names, sizes, reading | 40 to 60 | | do it |
| 10 | Errors instead of panics, `Option` and `String` in GPU code | about 0 | | do it, with 1 |
| 11 | Launch structs by field name | about 0 | | do it, with 1 |
| 12 | Neural plugins: shared reading, checks, choice of GPU | 30 | | worth trying |

## Proposals

### 1. `av-gpu` as our crate for GPU computing

**Now.** `crates/av-gpu` has 2 lines and only links runtimes. About 950 lines of `av-depthmap` and of the program library have nothing to do with depth maps:

| What | Where | Lines |
|---|---|---|
| Runtimes, opening a client, statistics, test client | `av-depthmap/src/backend.rs` | 180 |
| `--backend` requests, listing devices, each card once | `av-depthmap/src/gpu.rs` | 312 |
| Work shared among GPUs (`on_gpus`) | `plugins/alicevision/src/programs/mod.rs:168-220` | 53 |
| Grids past Vulkan's 65,535 cubes | `av-depthmap/src/optimize.rs:55-69` | 14 |
| `Float3` and its operations in kernels | `av-depthmap/src/math.rs` | 76 |
| Eigenvectors of a symmetric 3x3 matrix in kernels | `av-depthmap/src/eigen.rs` | 230 |
| Levels, half products, bilinear and trilinear sampling | `av-depthmap/src/pyramid.rs:21-27, 107-212` | about 105 |

Written again and again around it:

- **`BufferArg::from_raw_parts`** (unsafe, takes a length by hand) in 7 files: `downscale.rs:75-80`, `normal_map.rs:98-99`, `optimize.rs:224`, `pyramid.rs:64-65`, `refine.rs:712`, `retrieve.rs:122`, `similarity.rs:394`. Handle and length are carried side by side; `refine.rs` and `optimize.rs` pass the length again at every use.
- **Byte sizes** by hand in `client.empty(n * size_of::<T>())`: 12 places. A buffer's element type is known only to whoever made it.
- **`div_ceil(8)` with `CubeDim::new_2d(8, 8)`**: 8 places in 7 files.
- **Splitting a dispatch** so that the system does not kill it: three times by hand (`downscale.rs:57-93`, `similarity.rs:383-425`, `refine.rs:829-857`), and a periodic flush at `optimize.rs:313` and `refine.rs:934`.
- **Taking interleaved results apart** (`every`): `refine.rs:723`, `retrieve.rs:145`.

**No generics over runtimes are needed.** In CubeCL 0.11.4, which the workspace locks, `Client` and `Device` have no runtime parameter, and `kernel::launch(client, ...)` has none either. A crate of ours should not bring `R: Runtime` back.

**Proposal.** The crate in modules:

```rust
// device: Backend, Request, Gpu, Selection, gpus(), client(), watch() as they are, with GpuError

// buffer: the only unsafe code
pub struct Buffer<T> { handle: Handle, len: usize, of: PhantomData<fn() -> T> }
impl<T: CubeElement> Buffer<T> {
    pub fn upload(client: &Client, values: &[T]) -> Self;
    /// What it holds is undefined until a kernel has written it.
    pub fn uninit(client: &Client, len: usize) -> Self;
    pub fn arg(&self) -> BufferArg;               // the length is always the right one
    pub fn len(&self) -> usize;
    pub fn read(&self, client: &Client) -> Result<Vec<T>, GpuError>;
    /// Interleaved values, one list for each of the N.
    pub fn read_channels<const N: usize>(&self, client: &Client) -> Result<[Vec<T>; N], GpuError>;
}

// grid
pub const TILE: CubeDim;                           // 8 x 8
pub fn tiles(width: u32, height: u32) -> CubeCount;
pub fn tiles_3d(width: u32, height: u32, depth: u32) -> CubeCount;
pub fn linear(cubes: u32) -> CubeCount;            // today's linear_grid

// split: launches part by part and flushes after each
pub fn in_parts(client: &Client, items: Range<u32>, per_part: u32,
                launch: impl FnMut(Range<u32>)) -> Result<(), GpuError>;

// share: today's on_gpus, for any error type
pub fn on_gpus<S, E: Send>(clients: &[Client], items: Range<usize>,
    state: impl Fn() -> S + Sync,
    work: impl Fn(&Client, &mut S, usize) -> Result<(), E> + Sync) -> Result<(), E>;

// kernel: math (Float3), eigen, sample (Level, level_info, next_level, product, bilinear, trilinear)
```

`normal_map.rs:85-113` today:

```rust
let input = client.create_from_slice(f32::as_bytes(depth));
let output = client.empty(depth.len() * 3 * size_of::<f32>());
// Safety: each handle holds as many values as its argument says.
let (input, output_argument) = unsafe {
    (
        BufferArg::from_raw_parts(input, depth.len()),
        BufferArg::from_raw_parts(output.clone(), depth.len() * 3),
    )
};
normals_kernel::launch(
    client,
    CubeCount::new_2d(width.div_ceil(8), height.div_ceil(8)),
    CubeDim::new_2d(8, 8),
    input, output_argument, camera.launch(), width, height,
);
f32::from_bytes(&client.read_one_unchecked(output)).to_vec()
```

With the crate:

```rust
let input = Buffer::upload(client, depth);
let normals = Buffer::<f32>::uninit(client, depth.len() * 3);
normals_kernel::launch(client, tiles(width, height), TILE,
    input.arg(), normals.arg(), camera.launch(), width, height);
normals.read(client)
```

The loop in `refine.rs:829-857` becomes `in_parts(client, 0..planes, per_dispatch, |part| similarity_kernel::launch(...))?`.

**What stays in `av-depthmap`:** the camera, the pyramid with its colour conversion and Gaussian, matching, path optimization, refinement, the lists of depths. `--backend` and `--nbGPUs` as clap arguments stay with the programs (`mod.rs:121-166`). `downscale.rs` is an image filter and the natural first tenant beside depth maps; it can move once a second program uses it.

**A second user: warping an image.**

```rust
#[cube(launch)]
fn warp_kernel(source: &[f16], map: &[f32], out: &mut [f32], level: Level, width: u32, height: u32) {
    if ABSOLUTE_POS_X >= width || ABSOLUTE_POS_Y >= height { terminate!(); }
    let at = (ABSOLUTE_POS_Y * width + ABSOLUTE_POS_X) as usize;
    let color = bilinear(source, &level, map[at * 2], map[at * 2 + 1]);
    out[at * 4] = f32::cast_from(color.l);
    // ... the other three
}

pub fn warp(client: &Client, image: &Buffer<f16>, level: LevelLaunch, map: &[f32],
            width: u32, height: u32) -> Result<Vec<f32>, GpuError> {
    let map = Buffer::upload(client, map);
    let out = Buffer::<f32>::uninit(client, (width * height * 4) as usize);
    warp_kernel::launch(client, tiles(width, height), TILE,
        image.arg(), map.arg(), out.arg(), level, width, height);
    out.read(client)
}
```

For this `Level` must also derive `CubeLaunch`, and `Color` needs neutral field names (`l, a, b` are CIELAB today). The sampler clamps like upstream's mipmaps, so a program whose CPU code treats borders otherwise needs its own sampler.

**A third: matching descriptors.** `in_parts(client, 0..queries, per_part, |part| match_kernel::launch(client, linear(...), ..., left.arg(), right.arg(), best.arg(), ...))`, then `best.read_channels::<2>(client)`. Only the kernel is new. `on_gpus` shares the image pairs.

**burn.** `Cargo.lock` has one CubeCL (0.11.4), so `burn::cubecl` is the same crate and `Client` the same type. Three things follow:

- Our crate must not depend on burn: builds of the programs would then link it.
- A kernel of ours can work on a tensor's memory (`CubeTensor` has a public `handle`), but only through burn's backend extensions. The workspace turns `fusion` on, and with it a tensor's primitive is a fusion handle, not a buffer. For pre- and postprocessing, reading the values back is simpler. Not worth more now.
- `CubeClRuntimeConfig::set` (`plugins/neural/src/gpu.rs`) panics if the configuration was already set or read. Whoever opens the GPU first decides. In a C API with both depth maps and networks in one process, this belongs into one `av_gpu::configure(cache: Option<PathBuf>)` that uses `try_set`.

**Saves.** About 65 lines at the call sites, against about 90 new ones for `Buffer`, grids, parts and the error: with one user the code grows by about 25. The gain comes with the second user, who would otherwise copy or depend on `av-depthmap`. Fairly sure.

**For a C API.** Helps: a handle for a device and one for its buffers, without raw lengths.

**Risks.**
- Numbers do not change if the flushes stay where they are.
- Moved kernel functions are the same code, but inlined kernels should still be compared with the examples `compare_pyramid`, `compare_volume`, `compare_sgm` and `compare_normals`. The hazards in `docs/agents/depth-maps.md` (two `level_info` loops, fused products, division by constants on Metal) move with the code and must stay documented there.
- `arg` can be safe only as far as length goes. The halving kernel binds one buffer as input and output (`pyramid.rs:58-75`); this stays allowed and commented.
- The crate would then need `av-telemetry` and `av-core`, so its row in the architecture table moves below them. The manifest says `av-gpu` is separate because features cannot depend on the target; the targets' runtimes in `av-depthmap/Cargo.toml` would move with it. This has to be tried on each target.

**Effort.** Medium. No new dependency.

**Verdict:** do it, before the next kernel outside depth maps.

### 2. One patch comparison for SGM and refinement

**Now.** Projection, inside test, choice of levels, alpha test and weighted correlation are written twice: `similarity.rs:242-311` (70 lines) and `refine.rs:356-429` (74). Only the last step differs: SGM scales to 0..254, refinement goes through a sigmoid. The sample point is written with `add`/`scale` in one and by component in the other, but the order of operations is the same. `Patch` is declared twice (`similarity.rs:77-84`, `refine.rs:250-258`), and the second halves of `patch_at` (116-134) and `refine_patch` (271-308) compute the same but for one step: refinement normalizes the x axis, SGM does not.

**Proposal.**

```rust
#[derive(CubeType, Clone, Copy)]
pub(crate) struct Comparison { pub valid: bool, pub similarity: f32 }   // -1 is best

#[cube]
pub(crate) fn compare(rc_pixels: &[f16], tc_pixels: &[f16], rc: &Camera, tc: &Camera,
    rc_image: &Image, tc_image: &Image, patch: &Patch, setup: &Setup,
    #[comptime] one_level: bool) -> Comparison;

#[cube]
fn facing(rc: &Camera, tc: &Camera, centre: Float3, #[comptime] unit_x: bool) -> Patch;
```

In the SGM kernel, 70 lines become:

```rust
let found = compare(rc_pixels, tc_pixels, &rc, &tc, &rc_image, &tc_image, &patch, &setup, one_level);
if found.valid {
    value = clamp((found.similarity + 1.0) * 0.5, 0.0f32, 1.0f32) * 254.0;
}
```

**Saves.** About 144 + 20 lines become 95: 70. Sure of the count.

**For a C API.** Neutral.

**Risks.** CubeCL fuses `a * b + c`, and compilers may reorder within what they are allowed. The dumps of volume and maps must be equal bit for bit before and after on Metal, and on Vulkan if it can be had. Kernels cannot return early, so `valid` is a variable set inside. Speed should not change, as cube functions are inlined; measure it.

**Effort.** Small.

**Verdict:** do it, only if the bits are equal.

### 3. A view's depth map computed in `av-depthmap`

**Now.** The program holds the algorithm's upper half: `depth_map_estimation.rs:300-306` (downscale that fits), 309-500 (settings, half of it upstream's rules for tiles and small images), 502-561 (tiles and their views), 592-722 (images kept between views, matching, refinement, merging of tiles). `av-depthmap` offers only single steps, so a C API would have to repeat 220 to 400 lines. Every step also gets sizes separately and asserts them: `DepthMap` has no size, `Refined` is six lists, the program's `Map` is a pair of lists.

**Proposal.**

```rust
// av-depthmap::view
pub struct Options { /* what the command line says, plain values with Default */ }
impl Settings {
    pub fn new(options: &Options, largest: (u32, u32), downscale: u32) -> Result<Self, SettingsError>;
}
/// The images a GPU has, kept from one view to the next.
#[derive(Default)] pub struct Images(BTreeMap<usize, Pyramid>);

pub fn depth_maps(client: &Client, cameras: &Cameras, sfm: &SfmData, view: usize,
    settings: &Settings, images: &mut Images, progress: &Progress) -> Result<ViewMaps, Error>;
```

The program keeps the options, the range, `on_gpus` and the files. Its call site changes from `match_view(client, &cameras, &sfm, rc, &settings, pyramids, &matching)?` to `av_depthmap::depth_maps(...)`: the same arguments, another crate.

**Saves.** Nothing: 220 lines move without the settings, 400 with them, and `Options` adds about 40.

**For a C API.** Helps most of all here: one call for a depth map, with testable rules for its settings.

**Risks.** None for numbers. Messages name options (`--sgmScale`); the error should carry the names, so that messages stay.

**Effort.** Medium.

**Verdict:** do it. Move `match_view` and `plan_view` first, the settings when the API is made.

### 4. A surface from a point cloud in one call

**Now.** `meshing.rs` and `lidar_meshing.rs:mesh_region` run the same chain: `PointCloud::new`, `create_dense`, `Tetrahedralization::new`, `GraphFiller::new`, `build`, `binarize`, `Mesher::new`, `graph_cut_post_processing`, `create_mesh`, `post_process`. That is about 25 lines each, with the same progress steps. `create_dense` takes 10 arguments, of which `folder`, `landmarks` and `fuse` allow combinations that make no sense: `fuse` without `folder` is ignored silently (`point_cloud.rs:441, 459`). `GraphFiller<'a, 'b>`, `RayMarching<'a, 'b>`, `Mesher<'a, 'b>` and `Tetrahedralization<'a>` borrow from each other, which no C handle can hold.

**Proposal.**

```rust
pub enum Points<'a> {                    // replaces folder, landmarks and fuse
    Landmarks,
    DepthMaps { folder: &'a Path, fuse: &'a FuseParams, landmarks: bool },
}
pub struct SurfaceSettings { pub graph: GraphSettings, pub filter: HallucinationFilter,
                             pub max_connected_helpers: i32 }
pub struct Surface { pub mesh: Mesh, pub cams: Vec<Vec<u32>> }

pub fn surface(cameras: &Cameras, cloud: &PointCloud, settings: &SurfaceSettings,
               steps: [Progress; 4]) -> Result<Surface, Error>;
```

In `lidar_meshing.rs`, everything after `create_dense` becomes `Ok(surface(&cameras, &cloud, &settings, [dividing, weighing, cutting, building])?.mesh)`. The borrows stay, inside one function. `lidar_meshing.rs` can also write its settings with `..CloudSettings::default()`, as all but two fields are the defaults.

**Saves.** 50 lines become 25: 20 to 30.

**For a C API.** Helps: cloud in, mesh out, no lifetimes.

**Risks.** Numbers do not change. `meshing.rs` writes the raw cloud between dividing and weighing; that has to come before the call, which changes the order of its progress steps.

**Effort.** Small.

**Verdict:** do it.

### 5. FBX document with a small writer

**Now.** `av-mesh/src/formats/fbx.rs:99-478` writes the document in 380 lines. The form `node(w, "Name", |_| Ok(()), |w| ...)` for a node without attributes appears 16 times and takes 4 to 6 lines each once formatted; attributes are appended one call a line.

**Proposal.** Keep the streaming writer, but give attributes as values:

```rust
enum Value<'a> { I32(i32), I64(i64), F64(f64), Bool(bool), Text(&'a str),
                 I32s(&'a mut dyn Iterator<Item = i32>), F64s(&'a mut dyn Iterator<Item = f64>) }
impl<W: Write + Seek> Document<W> {
    fn node(&mut self, name: &str, values: &[Value], children: impl FnOnce(&mut Self) -> FbxResult<()>) -> FbxResult<()>;
    fn group(&mut self, name: &str, children: impl FnOnce(&mut Self) -> FbxResult<()>) -> FbxResult<()>;
    fn leaf(&mut self, name: &str, values: &[Value]) -> FbxResult<()>;
}
```

Before and after, one object:

```rust
node(
    w,
    "Model",
    |a| {
        a.append_i64(model_id(*index))?;
        a.append_string_direct(&object_name(&name, "Model"))?;
        a.append_string_direct("Mesh")
    },
    |w| { ... },
)?;

let named = object_name(&name, "Model");
w.node("Model", &[I64(model_id(*index)), Text(&named), Text("Mesh")], |w| { ... })?;
```

With the iterator variants, `values` must be `&mut [Value]` or the two arrays need methods of their own; the latter reads better.

**Saves.** About 150 lines removed, 30 to 40 added: 100 to 130. Medium sure, as it depends on the formatter. A full tree in memory would save no more and copy the arrays.

**For a C API.** Neutral.

**Risks.** The file must be the same byte for byte, which is easy to test: its time stamps are constant.

**Effort.** Small.

**Verdict:** do it.

### 6. One way to run a program

**Now.** 63 files have the same `match av_cli::parse(command(), arguments)` block. The plugins repeat it with their own ending: `depth/program.rs:59-74`, `depth-fill/program.rs:68-82`, `segmentation/program.rs:89-108`, `scene-preview/program.rs:90-99`. The endings differ: only `scene-preview` uses `av_cli::finish`, which completes the progress; `depth` and `depth-fill` do not complete it, and of `segmentation` only the video program does.

Around it, in this part alone:

- `--rangeStart`/`--rangeSize`, declared in three plugins (`depth` 44-55, `segmentation` 69-80, `scene-preview` 75-86) and evaluated there. The depth map programs have the same 11 lines twice (`depth_map_estimation.rs:762-772`, `depth_map_filtering.rs:136-146`). The two groups do not mean the same: in the plugins a `rangeStart` of -1 is all images, in the depth map programs a `rangeSize` of -1. `lidar.rs:72-90` divides the regions into parts instead.
- Loading a scene with the same message.
- "Two images have the same name": `depth` 101-111, `segmentation` 149-162, `scene-preview` 215-221.
- `rayon::ThreadPoolBuilder...build_global()`: 27 times in the workspace.

**Proposal.**

```rust
// av-cli
pub fn run<E: Display>(command: Command, arguments: Vec<OsString>,
                       program: impl FnOnce(&ArgMatches) -> Result<(), E>) -> ExitCode;
/// What `--rangeStart` and `--rangeSize` pick; `all` says which of them is -1 for all items.
pub fn view_range(arguments: &ArgMatches, count: usize, all: AllBy) -> Result<Range<usize>, RangeError>;
pub fn start_threads(arguments: &ArgMatches, limit: usize) -> Result<(), ThreadError>;
```

```rust
// before: 16 lines in depth/program.rs; after:
pub fn run(arguments: Vec<OsString>) -> ExitCode { av_cli::run(command(), arguments, estimate) }
```

`run` also calls `av_telemetry::finish()`. The AliceVision programs share one such call (`plugins/alicevision/src/lib.rs:41`), which goes when their `run` functions change.

**Saves.** Here 45. Over all 63 programs about 4 to 5 lines each, and about 3 for each of the 27 thread pools: about 300. The other parts of this analysis cover those programs and may count them too.

**For a C API.** Neutral; the C API does not go through the command line. `build_global` in a library call would be harmful, so it should stay in programs only.

**Risks.** `depth` and `depth-fill` would now report full progress at their end, which looks like the intent.

**Effort.** Small.

**Verdict:** do it.

### 7. Edges of a mesh, and one nearest neighbour index

**Now.** "All edges with their triangles, sorted, then group by group" is written four times: `filtering.rs:410-434`, `filtering.rs:464-486` (without the triangle), `subdivide.rs:53-70, 93`, `uvatlas.rs:281-287`. `PointTree` over kiddo exists twice: `av-mesh/src/visibility.rs:61-101` and `av-fusecut/src/point_cloud.rs:128-171`, with the same constructor and message. `av-fusecut` already depends on `av-mesh`. The corners of a triangle as points are looked up in 6 places (`bvh.rs:72,160`, `texturing.rs:260,396`, `uvatlas.rs:146`, `visibility.rs:146`).

**Proposal.**

```rust
impl Mesh {
    /// Each edge of each triangle, `points` ascending, in the order of (points, triangle).
    pub fn sorted_edges(&self) -> Vec<Edge>;           // Edge { points: [u32; 2], triangle: u32 }
    pub fn corners(&self, triangle: usize) -> [Vector3<f64>; 3];
}
```

```rust
// filtering.rs:410-434, 25 lines, becomes
let edges = self.sorted_edges();
let mut out = vec![false; self.triangles.len()];
let mut any_boundary = false;
for group in edges.chunk_by(|a, b| a.points == b.points) {
    any_boundary |= group.len() < 2;
    for edge in group {
        if (group.len() < 2) == !invert { out[edge.triangle as usize] = true; }
    }
}
```

`av_mesh::PointTree` gets `any_within`, and its `nearest` returns the distance too.

**Saves.** Edges about 35, index about 25: 60. Sure.

**For a C API.** Neutral.

**Risks.** The sort keys are total, so the order is the same as now, parallel or not. `subdivide` numbers new points in that order; keep it. The nearest neighbour queries are the same calls.

**Effort.** Small.

**Verdict:** do it.

### 8. One search for the next hit in ray marching

**Now.** `march.rs:123-210`: `next_from_facet`, `next_from_edge` and `next_from_vertex` (88 lines) each return the first sure hit, or else the first ambiguous one.

**Proposal.**

```rust
fn first_hit(&mut self, facets: impl IntoIterator<Item = Facet>,
             skip: impl Fn(Geometry) -> bool) -> Geometry;

// next_from_facet, from 26 lines:
let facets = (0..4).filter(|&i| i != from.local).map(|i| Facet::new(from.cell, i));
self.first_hit(facets, |_| false)
```

**Saves.** 35. Sure.

**For a C API.** Neutral.

**Risks.** The facets must come in the same order, and `self.point` must be set back at the end as now. The iterators borrow the tetrahedralization and not `self`: copy the reference out first. This is a hot loop; it stays generic and inlined, but `cells_of_edge` must not become slower. Compare the graph's weights and the time.

**Effort.** Small.

**Verdict:** do it.

### 9. The map files of a view

**Now.** `<view>_depthMap.exr`, `_simMap.exr`, `_nmodMap.png` and `_normalMap.exr` are put together by hand: `av-mvs/cameras.rs:172`, `maps.rs:49-82`, `point_cloud.rs:186-188` with uses at 289, 331, 521, 535 and 935, `depth_map_filtering.rs:178,186,224`, `depth-fill/program.rs:198,330`. "Read the depth map, warn and skip if it is empty" is there three times (`point_cloud.rs:331-337, 521-527, 935-941`). Size checks are at `point_cloud.rs:538`, `depth_map_filtering.rs:188-198` and `depth-fill/program.rs:200`. `DepthSimMaps::similarity` also holds step sizes, told apart by the text `"pixSizeMap"` (`write_second`). The depth of a pixel as a point, `center + ray.normalize() * depth`, is written at `point_cloud.rs:402, 963` and `space.rs:260, 318`.

**Proposal.** In `av-mvs`:

```rust
pub enum MapKind { Depth, Similarity, PixelSize, Normal, Consistent }   // name, extension, storage
pub struct MapFolder<'a>(pub &'a Path);
impl MapFolder<'_> {
    pub fn path(&self, view: u32, kind: MapKind, suffix: &str) -> PathBuf;
    /// Checked to have the size of the camera's image.
    pub fn read(&self, camera: &Camera, kind: MapKind) -> Result<Map, MapError>;
}
impl Camera { pub fn point_at(&self, pixel: Vector2<f64>, depth: f64) -> Vector3<f64>; }

/// A depth and another value for each pixel, with its size.
pub struct DepthMaps { pub size: (u32, u32), pub depth: Vec<f32>, pub other: Vec<f32> }
```

```rust
// depth_map_filtering.rs:185-198 becomes
let (depth, similarity) = (maps.read(camera, Depth)?, maps.read(camera, Similarity)?);
```

**Saves.** 40 to 60, less if `DepthMaps` does not replace the program's `Map` and `maps_of`. Medium sure.

**For a C API.** Helps: a map that knows its size.

**Risks.** `point_at` keeps the order of operations. Callers that go through `f32` first (`back_project`, `camera_hexahedron`) keep their casts. `point_cloud.rs` accepts missing maps and treats sizes less strictly: keep that there.

**Effort.** Small to medium.

**Verdict:** do it.

### 10. Errors instead of panics, `Option` and `String`

**Now.** A lost device or too little memory is a panic: `read_one_unchecked` at `downscale.rs:92`, `normal_map.rs:112`, `pyramid.rs:84`, `retrieve.rs:143`, `similarity.rs:432-433`, `refine.rs:720`, and `flush().expect(...)` at `similarity.rs:424`, `optimize.rs:313`, `refine.rs:854, 881, 935`. `gpu.rs` and `backend.rs` return `String`; matching and refinement return `Option`, whose one meaning ("a camera's matrices cannot be inverted") is written out by three callers. `av_mesh::formats` readers return `String` too.

**Proposal.**

```rust
#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no GPU to compute on: {0}")] Unavailable(String),
    #[error("'{0}' does not name a GPU")] Request(String),
    #[error("the GPU failed: {0}")] Run(#[from] ServerError),
}
// av-depthmap
pub enum Error { #[error(transparent)] Gpu(#[from] GpuError),
                 #[error("the matrices of view {0} cannot be inverted")] Camera(u32) }
```

CubeCL has what is needed: `read_one` and `flush` return `Result<_, ServerError>`.

**Saves.** Nothing.

**For a C API.** Required: a panic must not cross it.

**Risks.** `ServerError` prints a backtrace in its message, so ours should format only the reason. Whether every driver failure arrives as an error and not as a panic inside CubeCL is not known.

**Effort.** Small, together with 1.

**Verdict:** do it.

### 11. Launch structs by field name

**Now.** Kernel parameters are passed by position, up to 11 numbers of the same type in a row: `SetupLaunch::new` (`similarity.rs:409`, `refine.rs:816`), `PathLaunch::new` (`optimize.rs:245`), `GuideLaunch::new` (284), `RetrievalLaunch::new` (`retrieve.rs:132`), `UpscaleLaunch::new` (`refine.rs:792`), `SurfaceLaunch::new` (900), `ImageLaunch::new` (twice). Swapping two compiles.

**Proposal.** No macro is needed. CubeCL's derive makes a plain struct whose fields keep the visibility of the original's (`cubecl-macros-0.11.4`, `generate_struct.rs`, `launch_field`), and for numbers the type is the number's own:

```rust
SetupLaunch { step: settings.step, half_window: settings.half_window, ..., mipmap_level: level }
```

One `Pyramid::launch(scale) -> ImageLaunch` replaces the closure at `similarity.rs:374-382` and `image_of` at `refine.rs:727-730`.

**Saves.** About 8. **For a C API.** Neutral. **Risks.** None for numbers. **Effort.** Small. **Verdict:** do it when 1 touches these places.

### 12. Neural plugins: reading, checks, and which GPU

**Now.**

- Images are read alike in `depth/picture.rs:42-75` and `segmentation/picture.rs:24-49`, except that one rounds to 8 bits and the other cuts, and that mean, spread and size differ.
- The check that weights fit is there twice: `depth/network.rs:415-423`, `segmentation/weights.rs:25-32`.
- `neural/gpu.rs` takes burn's default device. There is no `--backend` as for depth maps, and the GPU is not registered for the statistics.

**Proposal.** In `plugin_neural`:

```rust
pub struct EightBit { pub values: Vec<f32>, pub size: (usize, usize), pub orientation: Orientation }
pub fn read_srgb(path: &Path, colors: &ColorConfig, cut: fn(f32) -> f32) -> Result<EightBit>;
pub fn channels(small: &[f32], size: (usize, usize), orientation: Orientation,
                number: impl Fn(usize, f32) -> f32) -> Vec<f32>;
pub fn check_weights(result: &ApplyResult) -> Result<()>;
```

For the device, `open` can take an `av_gpu::Gpu`: `Device::cuda(index)` and `Device::rocm(index)` map directly. For Vulkan and Metal, burn counts discrete, integrated and virtual GPUs separately while ours lists them in one row, so a mapping is needed. That was not worked out.

**Saves.** About 30 for reading and checks; the device part adds code.

**For a C API.** Neutral. **Risks.** Rounding must stay with each caller, or masks and depths change. **Effort.** Small; the device medium and after 1.

**Verdict:** worth trying: the first two parts soon, the device when somebody has two GPUs.

## Should stay apart

- **`plane_hit` (`march.rs:214-241`) and `segment_in_triangle` (`hexahedron.rs:106-126`)**: the same idea, but one normalizes the normal, so results differ in the last digits.
- **Scaling a calibration** in `cameras.rs:250-278`, `maps.rs:121-125` and `av-depthmap/camera.rs:31-35`: the last multiplies by a reciprocal cast to `f32`. The first two could share a function, for about 5 lines: not worth a proposal.
- **The three marching loops of `graph_cut.rs`** (184-212, 233-244, 290-361): their stop conditions are the algorithm.
- **Segmentation of cells** in `mesher.rs:200-227` and 280-306: one leaves infinite cells out and works on one status, the other takes all. The second also marks cells when pushed, the first when popped.
- **Bilinear sampling** in `depth-fill/fill.rs`, `scene-preview/overlay.rs`, `segmentation/masks.rs`, `texturing.rs` and the kernels: different rules at borders and for invalid values.
- **`TriangleBvh` and `RayMesh`**: they already share the tree; the traversals answer different questions.
- **OBJ writing and `to_scene`** (`textured.rs:102-145`, `formats/mod.rs:123-168`): corners are numbered by different rules, which shows in the files. `Mesh::write_obj` should move from `clean.rs:357-400` to `formats`.
- **A trait for mesh formats**: two matches over one enum are shorter and clearer.
- **The three regions** (`av_mvs::Region` in pixels, `scans::Region` in space, the one in `segmentation/masks.rs`): different things with one name. Renaming `scans::Region` would help readers.
- **Forwards and backwards in `clean.rs:create_path`**: mirror images that are harder to read as one.
- **SAM 3's tracker**: `Module` structs have to follow the names of the weights; its small helpers are already as short as they get.
- **`Cameras.cameras[i]`** (about 45 uses): an `Index` impl saves characters, not lines.

## What else stands in the way of a C API

- `Views`, `Inputs`, `DepthSimMaps`, `ViewMaps` and the types of `av-fusecut` borrow. Calls that take everything at once (3 and 4) hide that better than owned copies would.
- Progress is always passed in, but nothing looks at a wish to cancel. `Progress::add` and `in_parts` would be the places to ask.
- Meshes, maps and textures are written straight to their final name, so a run that is stopped leaves half a file.
- `backend.rs` keeps the watched GPU in a global.
- The algorithm of `depth-fill` (`fill.rs`) is in a plugin. If the API is to offer it, it moves to a crate such as `av-mvs`.

## Read

In full: `av-mvs`, `av-depthmap/src`, `av-gpu`, `av-mesh/src` and `av-fusecut/src`; `depth-fill`, `neural`, `depth`, `scene-preview` and `segmentation`, the last without generated code but with `sam3/tracker.rs`; `lidar.rs`. In part: `depth_map_estimation.rs` (from 240), `depth_map_filtering.rs` (from 120), `meshing.rs` and `texturing.rs` (from 250), `lidar_meshing.rs` (from 50), `programs/mod.rs` (from 95), `compare_sgm.rs`.

Of CubeCL 0.11.4 and burn 0.22.1: `BufferArg`, `Client`'s methods for buffers, `ServerError`, the derive for launch structs, the configuration, burn's `Device` and its access to primitives.

## Not covered

- Unit tests of these crates and the other examples of `av-depthmap`, except by searching.
- The declarations of options at the start of the programs named "in part", and `lidar_decimating`, `lidar_merging`, `mesh_decimate`, `mesh_filtering`.
- Whether proposal 2 keeps the bits, and whether moved kernels do: this needs a build and a GPU.
- How burn's list of GPUs maps to ours, and whether the runtime features work from one `av-gpu` on every target.
