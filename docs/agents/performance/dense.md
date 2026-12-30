# Speed-ups: depth maps, meshing, textures, networks

Part of the [speed-ups](README.md). Proposals, none of them built. Prototypes named `3-work/..` are kept as the README says.

Findings by value. mini6 is 6 Monstree photos at `--downscale 4`; on an M4 Pro, while other work was running, so small times vary.

What `meshing` spends on mini6 (3.46 s): point cloud 0.47, Delaunay 0.43, weights by rays 0.24, faces' weights and cut 1.12, post-processing 0.16, mesh cleaning 0.28 to 0.33, dense scene 0.60, OBJ 0.07, reading 0.05. With the exact findings about 2.1 s, with "the two edges as one" 1.8 s (sums of measured stages; the dense scene estimated).

### Mesh cleaning: look again only at the points that are wrong (`av-mesh/src/clean.rs`)
- Now: `Cleaner::new` (clean.rs:43) builds a `HashMap<(u32,u32), Vec<u32>>` with an allocation for every edge and a `Vec` per point; `clean_pass` (clean.rs:301) then walks all points up to 10 times, each with a `BTreeSet` and hash lookups; one thread. In `meshing` (`post_process`) and `meshFiltering`. Linear in the points, but every access misses the cache and the edge table alone needs over 100 bytes an edge.
- Proposal: the triangles of each point in one flat array (counting sort); neighbours found by looking through the point's own few triangles, no edge table. First pass: `wrong(p)` for all points in parallel, read only. Then only the wrong ones, in ascending order, from a heap; a split adds the points of its triangles: those above p to this pass, the others to the next. Whole code, 90 lines: `3-work/exp/src/bin/clean2.rs`.
```rust
let mut look: BTreeSet<u32> = (0..n).into_par_iter().filter(|&p| self.wrong(p)).collect::<Vec<_>>().into_iter().collect();
for _ in 0..passes { let mut heap = take(&mut look); // smallest first
    while let Some(p) = heap.pop() { for q in self.split(p) { if q > p && q < before { heap.push(q) } else { look.insert(q); } } } }
```
- Gain, measured again (`clean2`), stage only, both runs alike: 74,000 triangles (Monstree's, nothing to repair) 0.33 -> 0.005 s (65 times), 150,000 0.70 -> 0.008, 1.04 million with damage 10.1 -> 0.11 (92 times); 1.5 million triangles with 41,640 splits 16.4 -> 0.17 s (97 times; 2 runs). By extrapolation a mesh of 10 million triangles 110 -> about 1.2 s, and several GB less memory. It is 0.33 of `meshing`'s 3.5 s, so `meshing` 1.1 times, and most of `meshFiltering`.
- Same numbers: points, triangles and the list of old points compared with `Cleaner`'s in full: equal, also with a third of the copies damaged at random (41,640 new points in 4 passes). Only integers are computed. Difference: the errors for a triangle with a point twice must still be returned (the prototype asserts).
- Costs: replaces about 250 lines by about 120; less memory.
- Effort: small. Verdict: do it.

### Choosing views: list each view's landmarks once (`av-mvs/src/select.rs:35`)
- Now: `shared_points` walks ALL landmarks of the scene for one view, one thread, with a `BTreeMap` lookup in each. `plan_view` (depth_map_estimation.rs) calls it once for the view and twice per tile (`nearest_cameras_in_image`, 12 tiles for 12 MP at `--downscale 2`), `depthMapFiltering` once per view: views x landmarks x (1 + 2 x tiles). `depth_list.rs` (`observed`, `shared_range`) walks them again, once and once per other view, per tile: with 4 others and 12 tiles about 85 walks a view. The GPU waits meanwhile. The rays and angles are the same in all of a view's calls.
- Proposal: an index per camera of its landmarks, in the scene's order (counting sort, once); per view one pass that keeps `(position in the image, [(camera, angle)])`, used by all tiles and by `depth_list`.
```rust
struct Seen<'a> { starts: Vec<usize>, landmarks: Vec<&'a Landmark> } // starts[c]..starts[c + 1]
for l in seen.of(camera) { /* the body of shared_points */ }
```
- Gain, measured (`3-work/exp/src/bin/views.rs`, `nearest_cameras`): 984 views and 1.9 million landmarks 57 -> 18 ms a call, index 0.3 s once (24 copies of Monstree, whose views see 5 times as many landmarks as usual: 18 ms is the angles). 41 views: 13.5 -> 12.6 ms. Estimated from the 20 ns a landmark walked past: 5,000 views and 10 million landmarks 0.2 s a call, so 17 s a view of a 12-tile image next to 8 s of GPU (1.7 s at 1 million landmarks); `depthMapFiltering` 0.2 s a view where the rest takes 0.1 to 0.5 s. With the angles kept as well another 10 to 20 times less.
- Same numbers: the same landmarks in the same order, so the same `f32` sums; lists of all views compared: equal.
- Costs: 8 bytes an observation. 40 lines. Effort: small. Verdict: do it (large scenes).

### Depth maps: next view's images read while the GPU works (`programs/depth_map_estimation.rs:635` `match_view`)
- Now: a thread per GPU does everything of a view in turn: choose views, `read_linear` of up to 11 images, upload, shrink to grey and halve, SGM, refine, wait for the result, write EXR files. The GPU idles while the CPU reads and writes. The images already on the GPU are kept, so a next view needs only its new ones.
- Proposal: per GPU one thread that plans and reads view n + 1 (`sync_channel(1)`, as `plugins/segmentation/src/video_program.rs` already does) and one that writes the maps; the GPU thread only uploads. It must know which images are resident, so the reader keeps the same list of recently used ones.
```rust
let (send, next) = sync_channel::<Prepared>(1); // plan + Vec<(camera, Arc<LinearImage>)>
scope.spawn(move || for v in run { let plan = plan_view(..); let new = plan.images().filter(|c| resident.miss(*c)).par_bridge().map(read).collect(); send.send(..)? });
```
- Gain, estimated: docs/agents give 0.6 s of 0.95 s for reading and shrinking six images at downscale 8. In the log of a run at downscale 4 a view takes 3.0 to 3.6 s; fitted over its 5 warm views, 2.3 s of it do not depend on the number of depths compared (reading, optimizing, refining, writing). If 0.4 to 0.7 s of that is reading and writing: 1.15 to 1.25 times at downscale 4, below 1.1 at 2; more on network disks, and on a faster GPU. To be measured: log the time of `read_linear` and of the writers, which nothing does today.
- Same numbers: the same images, plans and dispatches in the same order. Costs: memory of one more view's images (12 MP as f32 RGB: 144 MB each), 80 lines. Effort: medium. Verdict: do it, after adding the two timings.

### Texturing: making the texture smaller is a quarter of the program (`av-image/src/resize.rs:103`)
- Now: `--downscale 2` (Meshroom's default) of an 8192 texture takes 1.22 of `texturing`'s 4.69 s (the program's log). `resize_with` is a direct 13 x 13 sum for each new pixel.
- Proposal and proof: "Resizing with the inner loop over eight new pixels" in [images.md](images.md) (4 to 10 times faster, equal values).
- Gain: 1.22 -> 0.12 to 0.3 s for each atlas: texturing 1.25 times for one atlas and 6 cameras, about 1 s for every further atlas.
- Same numbers: shown there. Effort: small. Verdict: do it. With reading ahead (next finding), the dense scene's faster load (0.63 -> 0.17 s, also in [images.md](images.md)) and this, texturing 4.7 -> about 2.4 s.

### Texturing: next camera read ahead (`av-mesh/src/texturing.rs:708` `generate_textures`)
- Now: for each camera in turn: read (0.08 to 0.10 s for 12 MP), exposure, colour and pyramid (0.20 s), draw (0.07 s); 2.2 of 4.7 s for 6 cameras (the program's log). Reading is one thread, drawing needs none of it. With more atlases than fit in memory every camera is read and decomposed again for each group.
- Proposal: `sync_channel(1)` between a thread that does `load` + `laplacian_pyramid` and the one that draws. Two of the former would be useful, with results taken in camera order. Two small things on the way: `load` turns RGBA into RGB on one thread, `laplacian_pyramid` copies the small level (`to_vec`).
- Gain, estimated: with the pyramid's parallel part at about 60 % use, per camera 0.37 -> 0.15 to 0.2 s: texturing 1.25 times for mini6; 1,000 cameras 370 s a group -> about 180 s.
- Same numbers: yes, cameras are drawn in the same order. Costs: 1 to 2 images with their bands (12 MP: 0.6 GB each); must come out of the memory that decides how many atlases go together, or groups change (results do not). Effort: small. Verdict: do it.

### Depth map filtering: keep the neighbours' maps (`programs/depth_map_filtering.rs`, `av-fusecut`)
- Now: views one after another; each reads its own map and those of up to 10 neighbours from disk, serially, so every map is decoded up to 11 times. Pixels are done in parallel. mini6 at 1008 x 756: 0.6 s for 6 views, 5.05 s of CPU time (8 cores used); views chosen by a walk over all landmarks (see "Choosing views").
- Proposal: keep decoded maps (last used, 11 + a few), read the missing ones in parallel, and write view n (EXR, twice) while n + 1 is computed.
- Gain, estimated: neighbours are mostly shared between following views, so reading falls 5 to 8 times. A 12 MP map is 48 MB of float, 0.1 to 0.2 s to read and decode: 1 to 2 s a view in turn at downscale 1, 0.3 to 0.5 at 2, against about as much computing. Program 1.5 to 2 times for large scenes, 1.1 for mini6.
- Same numbers: yes. Costs: 0.6 GB at 12 MP full size. Effort: small to medium. Verdict: do it.

### Weights of the cells' faces in parallel, each circumcentre once (`av-fusecut/src/graph_cut.rs:365`)
- Now: `binarize` calls `face_weight` twice per face on one thread and the double loop sees each inner face twice, so each cell's circumcentre (about 150 multiplications, tetra.rs:308) is computed 16 times. 0.45 s for 647,000 cells (0.73 s for 753,000), a sixth of `meshing`'s 3.5 s; linear in cells: 10 million points (65 million cells) 45 s.
- Proposal: `let centres: Vec<_> = cells.par_iter().map(circumcentre)`, then `[f32; 4]` weights per cell in parallel, and the edges fed from that.
- Gain, measured: 0.45 -> 0.024 s (19 times; under load 0.59 -> 0.07); `meshing` 1.14 times for mini6.
- Same numbers: every weight compared bit by bit with `face_weight` on two clouds: equal. Each weight depends on its own cell pair only.
- Costs: 40 bytes a cell for the time of the call (nothing next to the graph). 25 lines. Effort: small. Verdict: do it.

### importE57: every region looks at every point (`programs/import_e57.rs:194`)
- Now: for each region a walk over the whole cloud (`region.contains`), building a scene and writing it, one after another on one thread: points x regions. `--maxPointsPerBlock` is 1 million by default, so 100 million points make 100 to 400 regions. Scans are read one after another too, each thinned before the next is read.
- Proposal: regions in parallel, 4 at a time or so (each only reads the cloud; `parts` collected in order); as a second step sort the indices of the points into the undivided cells of the octree once and look only at cells that the grown region touches, indices ascending. For reading: scans in parallel, each with a `ScanFile` of its own, thinned at once, then added in the order of the files.
- Gain, estimated: 100 million points x 200 regions at 1.5 ns a point (24 bytes, in order) 30 s, at 400 regions 60 s, before any writing -> below 5 s. Reading: decoding is most of the docs' 9 s for 8.5 million points, so about 100 s for 100 million; with 8 scans at once 5 times less. The whole import of a large job perhaps 3 to 4 times faster.
- Same numbers: yes, the same points in the same order with the same numbers. Progress bars of scans run together. Costs: points of several scans in memory before thinning. Effort: small (regions, scans), medium (cells). Verdict: do it.

### Networks: images read ahead, results written behind (`plugins/depth/src/program.rs`, `plugins/segmentation/src/program.rs`)
- Now: read, infer, write, one image after another; the GPU idles while a 12 MP image is decoded and results are written as EXR or PNG. `picture::read` opens the file twice and converts to bytes on one thread. The video program already reads ahead, but writes its frames' masks in turn.
- Proposal: the same two channels as in the video program: reader -> GPU -> writer.
- Gain, estimated: decoding a 12 MP JPEG 0.08 to 0.1 s (as in texturing), writing a full size EXR 0.05 to 0.1. Depth (0.4 s an image by the docs) 1.3 to 1.6 times; segmentation (2 s) 1.05 to 1.1 times.
- Same numbers: yes, the network sees the same batches of one. Effort: small. Verdict: do it for depth; for segmentation it comes with it.

### ScenePreview: photos in parallel (`plugins/scene-preview/src/program.rs`, `overlay.rs`)
- Now: for each photo in turn: all landmarks projected (`draw_points`), photo read, painted, written as JPEG; every loop on one thread. With a mesh, `to_photo` removes the lens' distortion for each pixel (12 million times) on the thread that waits for Blender.
- Proposal: landmarks: `views.par_iter().try_for_each(..)` with a limit by memory (12 MP: 36 MB of photo, 48 of coverage, 144 as `f32` for the writer). Mesh: `to_photo` by rows with `par_chunks_mut`, and writing on another thread than the one that reads Blender's pictures.
- Gain, estimated: landmarks: 0.3 to 0.4 s a 12 MP photo on one of 14 cores -> 6 to 10 times in all. Mesh: the undistorting 1 to 3 s a photo -> 0.1 to 0.3 s; the program as much faster as Blender lets it.
- Same numbers: yes, each photo and each pixel stands for itself. Effort: small. Verdict: do it.

### Meshing: the dense scene (`programs/meshing.rs:314` `create_dense_sfm_data`)
- Now: a copy of the scene, then one landmark after another with a projection for each camera; then 137 MB of JSON: 0.60 s together, 17 % of `meshing`. Texturing needs 0.63 s to read it again.
- Proposal: landmarks made with `par_iter` and collected in order; the text by the parallel writer of [images.md](images.md).
- Gain: 0.60 -> about 0.15 s (from the writer's measured 4 times), `meshing` 1.15 times. Same numbers: yes. Effort: small. Verdict: do it.

### filter_by_pix_size in two steps (`av-fusecut/src/point_cloud.rs:224`)
- Now: one thread, for each point all neighbours in a radius (kd-tree), because a point dropped earlier no longer beats later ones. 0.13 s for 349,000 points, 0.93 s for 1.14 million (`--minStep 1`); it runs on up to 50 million points (`--maxInputPoints`), where by the same growth it takes 40 to 60 s of one thread.
- Proposal: in parallel ask the tree with the sizes as they were at the start. A neighbour that comes later (o >= k) decides at once; of an earlier one note in `beaten` whether it matters when kept or when dropped. Then in order over the points: dropped if one of the noted neighbours is in the noted state. `filter_parallel` in `3-work/fusecut/src/point_cloud.rs`, 45 lines.
- Gain, measured: 0.128 -> 0.032 s (4 times), 0.932 -> 0.184 s (5 times), with other work on the machine; `meshing` of a large job perhaps 1.1 times.
- Same numbers: all sizes compared bit by bit after each of 6 calls: equal. Comparisons only, no sums.
- Costs: 1.5 questions a point kept (8 bytes each). Effort: small. Verdict: do it.

### Max flow: arcs and nodes packed (`av-graph/src/max_flow.rs`)
- Now: structure of arrays with an extra level of indices (`around[k]` -> arc -> `heads`, `residual[a ^ 1]`), 7 arrays per node: 0.66 s for 647,000 cells and 5.2 million arcs, 0.84 s for 753,000; one thread, 20 % of `meshing`.
- Proposal: arcs sorted by node with `{head, sister, residual, back}` in 16 bytes, nodes in one struct with the parent's node beside the parent's arc (`Flow<f32>` in `3-work/exp/src/bin/flow.rs`).
- Gain, measured: 0.66 -> 0.54, 0.84 -> 0.69 s: 1.2 times (3 runs each).
- Same numbers: exact, it takes the same steps in the same order (same search order, same subtractions); the trees equal today's in 17 graphs. Effort: small. Verdict: do it together with the next.

### Reading the cameras of a scene (`av-mvs/src/cameras.rs`, `load_with`)
- Now: for each view all files of the folder are searched by `file_stem`, and each file is opened twice (`read_spec`, `read_exr_doubles`), on one thread. Views x files: 10,000 views 10^8 comparisons of paths.
- Proposal: `HashMap<&OsStr, Vec<&Path>>` by stem, once (its lists keep the errors for no and for several images); then `par_iter` over views for the headers, collected in order.
- Gain, estimated: at 30 to 50 ns a `file_stem` and comparison 3 to 5 s at 10,000 views (0.03 s at 1,000), and the headers from 10,000 x 2 opens in turn (0.1 ms each locally, about 2 s; 1 to 5 ms on a network disk, 20 to 100 s) down by the number of threads. Each chunk of depth maps, filtering, meshing and texturing pays it.
- Same numbers: yes. First error reported must stay the first in view order (`collect::<Result<Vec<_>,_>>` may give another: collect results, then look). Effort: small. Verdict: do it.

### Laser scans: regions of a run together (`programs/lidar_meshing.rs`, `lidar_decimating.rs`)
- Now: regions one after another. In each, reading, Delaunay, the cut and cleaning use one core; decimating is serial throughout (`Mesh::read`, meshoptimizer, writing).
- Proposal: 2 to 4 regions at a time where memory allows (scoped threads that take the next index; Meshroom's chunks by `--rangeSize` stay). Each has its own points and starts from the same `seed`.
- Gain, estimated: 60 to 70 % of a region's time is serial today, so with 4 at a time 2 to 2.5 times for `lidarMeshing` (4 minutes for the docs' 25 regions -> under 2), 3 to 4 times for `lidarDecimating`. With the serial findings of this report done first about 1.5 times for meshing.
- Same numbers: yes, nothing is shared. The first region's error must still be the one reported. Costs: memory times the number at once. Effort: small. Verdict: do it for decimating, worth trying for meshing.

### Point cloud: depth maps are read three times, view by view (`av-fusecut/src/point_cloud.rs`)
- Now: `fuse_from_depth_maps` reads each view's depth and similarity map, `create_vertices_with_visibilities` reads them twice more (once per scale), one view after another, parallel only inside. mini6: 0.47 of `meshing`'s 3.46 s.
- Proposal: a thread that reads ahead by some views (decoding and blurring included), consumers unchanged. For few views keep the maps between the passes.
- Gain, estimated: 1,000 views at 3 MP: 3,000 reads of about 30 ms (two files) = 90 s in turn; read ahead by 4 to 8 views leaves the computing only. Part of `meshing` in such a job: some minutes of it, 1.2 times at most.
- Same numbers: only if views are still added in order: positions are averaged by `f32`/`f64` sums in view order. Reading ahead keeps that. Do not run views in parallel. Effort: small. Verdict: do it.

### Depth maps: similarity volumes start with two uploads of 255s (`av-depthmap/src/similarity.rs`, `SimilarityVolume::new`)
- Now: a CPU vector of 255 per voxel is made and uploaded twice: 504 x 378 x 801 = 152 MB, twice, for each tile.
- Proposal: `client.empty(size)` and a fill kernel (`fill_kernel` is there already for other buffers).
- Gain, estimated: 300 MB at 5 to 10 GB/s = 30 to 60 ms of a view of 3 s (1 to 2 %); on discrete cards over PCIe about the same. Peak CPU memory falls by the volume.
- Same numbers: yes. Effort: small, 10 lines. Verdict: do it.

### Depth maps: 1 to 3 s in Apple's shader compiler at each start (`av-depthmap/src/gpu.rs`)
- Now: 14 kernels are compiled one after another when first used. the log of a run at downscale 4 (view 1): the pauses after CubeCL's last pass of a kernel, where only `newLibraryWithSource` and the pipeline remain, add up to 2.9 s: similarity 0.79, slice 0.87 (part of it may be waiting), halve 0.55, downscale 0.31, refine's similarity 0.22. View 1 took 3.30 s in all, no more than the warm views (3.0 to 3.6 s), though it has only 3 neighbours, so the GPU works during part of the compiling; the docs give about 2 s net. CubeCL's own part (IR to MSL) is below 0.1 s in all, with trace logging on.
- So CubeCL's kernel cache (`compilation.cache = true`, as `plugins/neural/src/gpu.rs` sets it) is NOT worth setting here: on Metal it stores only the MSL text (`cubecl-metal-0.11.4/src/compute/context.rs:104`) and compiles that again.
- Proposal: start a thread at program start that launches each kernel once on tiny buffers, while the main thread loads the scene and reads the first images. A pipeline archive (`MTLBinaryArchive`) would save it all but has to come from CubeCL.
- Gain, estimated: at most the time of loading plus reading, 0.5 to 2 s of a process. It counts where processes are short: a node in chunks of few views (Meshroom starts one for every 12 views, `DepthMap.json`: 36 s at downscale 4, 96 s at 2, so 2 to 6 %), nothing for a long run. The log is from a sandbox in which `com.apple.metalfe` could not reach its cache; outside macOS keeps compiled libraries of the same source, so measure a second start there first.
- Same numbers: yes (same kernels). Effort: small. Verdict: worth trying, only if a second start outside the sandbox is still slow.

### Networks: SAM 3 waits for the GPU several times an image (`plugins/segmentation/src/sam3`, `find`)
- Now: presence, scores and each mask are fetched by separate `into_data` calls; each ends fusion's graph and waits.
- Proposal: `burn::tensor::Transaction` with all of them, masks selected on the GPU by the indices; two waits instead of 2 + n.
- Gain, estimated: 1 to 5 ms a wait, so below 2 % of 2 s with few things, more with dozens. Same numbers: yes. Effort: small. Verdict: worth trying.

### Scans: thin and divide on one thread (`av-fusecut/src/scans.rs`)
- Now: `thin` sorts all points by distance from the scanner on one thread (order total, ties by index), then keeps points greedily; `Region::divide_into` filters all points of a region eight times per level; `Merger` numbers points through SipHash maps.
- Proposal: `par_sort_unstable_by` with the same key (ties are broken by index, so the result is the same as now); one stable partition into 8 children per level, children in parallel with `rayon::join`, collected in order; the hasher of `rustc-hash` or a sort in `Merger`. The greedy pass stays serial: what it keeps depends on order.
- Gain, measured (`misc.rs`, points of a room, 8 million): the sort 0.31 -> 0.07 s, of 1.3 s for `thin`: 1.2 times. Dividing is estimated: 100 million points 5 -> 1 s. Docs: 8.5 million points take 9 s to import and 4 minutes to mesh in 25 regions, so this is some 5 % of the import, nothing of meshing.
- Tried and rejected: testing blocks of points against those kept so far in parallel (as in filter_by_pix_size). Exact, but 0.8 -> 0.9 s and 1.3 -> 1.6 s: points come by distance from the scanner, so those of a block are near each other and the serial part stays.
- Same numbers: yes. Effort: small. Verdict: do it for the sort (one word); the rest is not worth it alone.

## Not exact

### Max flow: the two edges between the same cells as one
- Now: `binarize` (graph_cut.rs:365) adds each inner face from both of its cells, so every pair has two edges of the same capacity; upstream does the same.
- Proposal: one edge with twice the capacity (doubling is exact), added from the cell with the lower index: half the arcs and half the memory.
- Gain, measured: 0.66 -> 0.31 s, 0.84 -> 0.35 s (2.2 to 2.4 times, packing included).
- Same numbers: the cut is unique in exact arithmetic (the tree of the source is all it can still reach), but `f32` subtractions happen in another order, so a cell could change sides where a path's rest is within rounding of zero. It did not: 0 of 650,000 cells differ in 2 real graphs and 15 with other weights (scaled at random, small integers with many ties, all random; `stress.rs`), nor against `f64`. The logged flow value differs in its last digits. Test: the same comparison on more graphs. Verdict: worth doing if "same in all tests" is enough for the user.

### Similarity kernels: project the patch once, not each sample (`av-depthmap/src/similarity.rs`, `refine.rs`) (GPU)
- Now: for each voxel and each of 81 samples both cameras' whole 3 x 4 projections, two `exp` that are multiplied, a `sqrt` for the distance, and a loop over `level_info` for the offset of the pyramid's level.
- Proposal: project the patch's centre and its two axes once and add them in homogeneous coordinates (a division per sample stays); one `exp` of the summed exponents; the 81 distances as a table; level offsets as scalars of the dispatch.
- Gain, estimated, not measured (no GPU here): the kernel 1.2 to 1.4 times, so perhaps 1.1 times a view at downscale 4 and 1.2 at 2. Memory reads of the pyramid may be the limit instead: then nothing. Unrolling the patch's loops was tried before and was slower (docs).
- Deviation: positions differ by some 1e-4 of a pixel, so similarities by at most one step of 1/255 in few voxels. Test: `compare_volume` against upstream, bounds as today (98.1 % equal, 99.6 % within one step), then `compare_depth_maps.py`: SGM depths more than 1 % apart on no more than the 3.9 % by which upstream's own two builds differ.
- Effort: medium. Verdict: worth trying, similarity first, with a measurement before refine.

## CPU stages as CubeCL kernels

- **depthMapFiltering**: the best fit: for each pixel and neighbour a projection, a lookup, an integer count. 0.1 s a view on 8 cores now; reading is the limit once pixels are large, so first keep the maps (above). Today it computes in `f64`, which Metal lacks: `f32` moves points near the tolerance; expected below 0.1 % of pixels with another count. Test: pixels whose vote differs, bound: upstream's CPU against its CUDA build cannot be had (it is CPU only), so against `f64`. Verdict: not worth it now.
- **Texturing's pyramid** (0.20 s a camera, separable filters, `f32` already): 5 to 10 times on the GPU, deviation of rounding only (1e-6 relative; at most one step of 8 bits in under 0.1 % of texels). After reading ahead the CPU part is no longer waited for on small jobs; for 1,000 cameras worth trying. The drawing (atomic sums over triangles, `f64` barycentrics) stays on the CPU.
- **Resampling and colour** of images: too short after the findings of [images.md](images.md), upload and readback would cost as much.
- **Nearest neighbours** (point cloud, visibility): trees with random access; the [README](README.md) has the descriptor search 2.4 times slower on Apple's GPU than on the CPU. Not worth it.
- **Max flow, Delaunay, mesh cleaning, decimation, chart packing**: one step depends on the last. Not worth it.
- **Mesh smoothing**: 10 iterations take 8 ms for 192,000 triangles. Not worth it.

## Rejected, one line each

- Max flow in parallel parts (fixed point so that sums are exact, `flow.rs`): 16 parts 0.22 and 0.30 s against 0.31 and 0.35 of the merged serial one: too little for the code it needs.
- Delaunay in parallel: 12 % of `meshing`; the tetrahedra are unique, but their numbers follow the order of insertion and everything after depends on them: large, not exact without renumbering.
- Rays through the tetrahedra (0.24 s): parallel already; votes are whole numbers, so the order of the atomic sums does not matter.
- Solid angles in the mesher: about 30 ms an iteration on one thread, 2 iterations; `par_iter` over cells would do, 1 % of `meshing`.
- Point cloud: several views at once: the sums must be added in view order; reading ahead gets most of it.
- Edge padding of textures with distances apart and colours copied at the end (`misc.rs`, same bits): 0.197 -> 0.165 s of 4.7: not worth 40 lines.
- Decimation: up to 6 runs of meshoptimizer from the whole mesh, each depending on the last count; 0.065 s for 192,000 triangles, serial C code. Starting from the last result gives another mesh.
- `Mesh::read` of OBJ: 45 ms for 192,000 triangles (7 MB), of it 1 to 8 the file; 10 million triangles about 2.5 s once a program. Parsing lines in parallel and a faster hasher: 3 times, small.
- `texturing` reads the mesh's text a second time to look for `vt`: 10 ms; a flag from `read_obj` would do.
- BVH built on one thread, and subdivision's nearest neighbours too: 40 ms and 4 ms on mini6; `par_iter` over the edges of `subdivide::once` is exact and worth it only for meshes far coarser than the cloud.
- Chart packer (`uvatlas.rs`, `Packer::insert`) searches the whole tree from the root: with above 10,000 charts an atlas a "largest free size below" in each node would prune it, same places. 0.1 ms for 185 charts.
- Kernels of optimize.rs, one dispatch a slice (about 3,500 for 504 x 378): the docs measure 0.05 s for a volume of 252 x 189 x 201: small.
- Similarity 16 depths a dispatch, workgroups of 8 x 8: fine as they are; other sizes were tried before.
- SGM's result read back, smoothed on the CPU and uploaded for refining: some ms of 3 s.
- CubeCL's kernel cache for depth maps: see "shader compiler".
- Half precision for the depth network: a quarter less time, depths up to 3 % off (docs).
- SAM 3's video, following several things in one batch: 0.5 s each today, perhaps 1.5 times for many things; padded pointers and masks change the sums by rounding. Worth trying only if videos with many things matter.
- Larger batches of images in depth and segmentation: images differ in size, the GPU is busy with one already; needs memory.
- `depth-fill`: neighbours by all pairs of images (images squared x 200 points): below 1 s up to 1,000 images; its solver's sums on one thread cannot be split without other bits.
- `depthMapTracksInjecting`: views in parallel already, its time is loading the scene and the tracks.
- Weights of the networks from the file: in parallel for the numbers already; 6 s of load once a chunk of 50 images.

## Read

In full: `av-mvs`; `av-fusecut` but `hexahedron.rs`; `av-graph`'s max flow; `av-mesh`: `clean`, `filtering`, `decimate`, `visibility`, `closest`, `bvh`, `views`, `uvatlas`, `subdivide`, `textured`, `texturing`; `av-depthmap`: `similarity`, `refine`, `optimize`, `depth_list` and the pipeline; plugins `depth-fill`, `scene-preview` (but `blender.rs`), `neural/gpu.rs`, `segmentation/weights.rs`, the programs of `depth` and `segmentation`; programs for depth maps, filtering, meshing, mesh filtering, decimating, texturing, lidar, E57 import, tracks injection. In part: `av-mesh/src/formats/mod.rs`, `sam3/tracker.rs`, `depth/network.rs`, `av-ingest/src/scans.rs` and CubeCL's Metal server.

## Not covered

- Nothing was run on a GPU: all numbers of the depth map pipeline and the networks come from logs and docs. The two timings that decide most (reading and writing per view) are not logged.
- No job with 1,000 or more photos, 100 million points or 10 million triangles was run: those numbers are extrapolated.
- Not read: `av-mesh/src/{colored,unwrap}.rs` and the readers and writers of FBX, glTF, PLY and STL; `av-depthmap/src/{camera,eigen,math}.rs`; the generated SAM 3 networks; `scene-preview/src/blender.rs`; the `e57` crate, where most of the time of reading scans goes.
- Peak memory was not measured.
