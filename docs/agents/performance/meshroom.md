# Speed-ups: Meshroom, its engine, and the start of programs

Part of the [speed-ups](README.md). Proposals, none of them built.

Measured on the M4 Pro with small programs that use the crates, built without LTO, medians of 3 to 9 runs, while other measurements were running. "Estimated" is said where nothing was run. Large jobs are Monstree's scene multiplied (views, poses and landmarks copied), or its views' metadata repeated; no real project of that size was at hand. The interface itself was not run (no GPU, no window here): what it costs per frame is measured on copies of the loops or estimated.

Ordered by value.

### 1. Scenes in USD are written two bytes at a time

- Now: `crates/av-sfmdata/src/io.rs:134` calls `openusd::usdc::CrateWriter::write_to_file`, which writes into a bare `File`; its `write_array_le_half` (openusd 0.9, `usdc/writer.rs:813`) writes each `half` on its own. `av:obsScale` and `av:obsDepth` hold one for each observation, so there are two system calls for every observation. Sampled in the release program (`convertSfMFormat`, Monstree): `write` is by far the most frequent top of the stack. The photogrammetry template writes 6 scenes with landmarks this way (bootstrap, expanded, transform, colorizing, intrinsics, exportImages), and the dense cloud.
- Measured, `save` of a scene: 41 views and 79,000 landmarks 0.85 s; 1,025 views 21.6 s; 3,075 views and 5.9 M landmarks 78 s.
- Proposal, no fork of the crate needed, `write` is public:
  ```rust
  let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
  CrateWriter::write(data, &mut out)?;
  out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
  ```
- Gain: 875 ms to 45 ms for Monstree's landmarks layer (19 times, measured, twice). About 5 s of a 41-view run through Meshroom; estimated 7 minutes of one with 3,000 views. The timings in the [overview](README.md) do not show it: they used `.sfm`. System calls cost less on Linux, so less there; not measured.
- Same numbers: the two files compared equal, byte for byte.
- Costs: 1 MB. Three lines.
- Effort: small
- Verdict: do it

### 2. Whole scenes are read, on the interface's thread, to count their views

- Now: `count_views` (`meshroom-core/src/evaluate.rs:1385`, used at 593 and 597) loads the whole scene, landmarks and observations too, for each node whose size is a number of views, and forgets it. In the photogrammetry template five nodes do in one evaluation: three read CameraInit's file, two (ExportImages, DepthMap) a reconstructed scene. `evaluate` runs for every change (`Document::new`, `model.rs:483`; also each step of a slider), up to every 300 ms while computing (`app.rs:1266`), when saving, and in the engine once before each node (`compute.rs:667`) and three times at the start.
- Measured:

  | | evaluation of the template |
  | --- | --- |
  | 41 views, nothing computed | 1 ms |
  | 41 views, scenes there | 38 ms |
  | 1,000 views, CameraInit computed | 46 ms (8 ms without its file) |
  | 10,000 views, CameraInit computed | 463 ms (72 ms without) |

  Loading a reconstructed `.usda` takes 16 ms for 41 views, 0.47 s for 1,025, 1.5 s for 3,075. So with 3,000 reconstructed views each change of a value would stop the window for about 3 s, and with 10,000 for about 10 s (estimated from these, linear).
- Proposal: keep the counts by file, and count again only when the file changed:
  ```rust
  type Key = (PathBuf, bool, SystemTime, u64);           // reconstructed, mtime, length
  static COUNTS: Mutex<BTreeMap<Key, Option<usize>>> = ...;
  ```
  One entry per path is enough. As a second step, a reader for views, poses, intrinsics and rigs only, for the first time a file is seen: for JSON 76 ms instead of 505 ms (measured on a 107 MB file, with `serde` skipping the rest); for USD, leave out `landmarks`.
- Gain: from 463 to about 72 ms at 10,000 views; from about 3 s to well below 0.1 s at 3,000 reconstructed views. For small projects 38 to about 1 ms.
- Same numbers: the same count of the same file. A file replaced within the clock's resolution by one of the same length would be missed; the programs replace files by renaming, so the inode can go into the key on Unix.
- Costs: some 30 lines, no dependency
- Effort: small (the cache), medium (the partial reader)
- Verdict: do it (the cache first)

### 3. Finding the images of a scene is quadratic, and every chunk does it

- Now: `Cameras::load` (`av-mvs/src/cameras.rs:141`) looks through all files of the images' folder for each view, taking each path's stem anew. Then `load_with` reads the header of each image, one after the other and twice (`read_spec`, `read_exr_doubles`). `depthMapEstimation` does so for all views in each chunk of 12.
- Measured: finding 11 ms for 1,000 views, 1.10 s for 10,000. Headers 68 µs per view (warm cache), 0.7 s for 10,000.
- Proposal: a map from stem to its files, made once (a second file of a stem is still an error); headers with `par_iter().map(..).collect::<Result<Vec<_>, _>>()`, which keeps the order.
- Gain: 1,100 ms to 1 ms (measured); headers estimated 5 times. With 834 chunks for 10,000 views 25 minutes in all, but a small part of the days that many depth maps take on one GPU.
- Same numbers: the same path for each view. With several broken images rayon may report another one than the first; collect all results, then take the first error.
- Costs: 15 lines
- Effort: small
- Verdict: do it

### 4. Each chunk of a node starts by reading the whole scene

- Now: chunks are processes of their own, started one after the other (`compute.rs`, `Worker::compute`). DepthMap has 834 chunks for 10,000 views, DepthMapFilter 417, ExportImages 250 (which reads two scenes), and each loads the scene whole. Starting a process costs next to nothing: 7 ms with the worker and the library, 5.6 ms as an executable (measured); it is the reading.
- Estimated: 5 s to load a scene of 10,000 views (1.5 s measured for 3,075), so about 1,750 loads and 2.4 hours in such a run, on one core with the GPU idle.
- Proposal: have the engine give one process several chunks. The programs already take `--rangeStart` and `--rangeSize`: for nodes whose chunks are contiguous, run chunks i to j as one range. Status, log and statistics files are one per chunk, which upstream's Meshroom also reads: the program would have to say when it passes from one chunk to the next, over the telemetry it has (progress counts views).
- Gain: up to 2.4 h of an estimated 20 to 50 h at 10,000 views, that is 5 to 10 %. Nothing worth it below 1,000.
- Same numbers: each view's map depends on the scene and the images only. To be checked for FeatureMatching and RelativePoseEstimating, whose random draws may be per process.
- Costs: the statuses become less exact when a process fails halfway; a stopped node loses no finished view but its chunk. Complexity in the engine.
- Effort: medium
- Verdict: worth trying, after a faster load of scenes, which may make it unnecessary

### 5. While computing, everything is worked out again to refresh the statuses

- Now: `poll` (`app.rs:1266`) replaces the document by `document.with(project.clone())` for each change of a status, up to three times a second: evaluation of all nodes, the status files of all chunks, the links; at the end of a computation also all views' metadata again (`views_changed`). `Worker::run` evaluates all nodes for each node it computes.
- Measured at 10,000 views: 72 ms for the evaluation even without finding 2's files, 2.6 ms for the clone, 13 ms for the statuses of one node with 834 chunks. So some 100 ms of every 300 on the interface's thread: it stutters while computing.
- Proposal: `Event::Changed` names the node; only `node_status` of that one is read again (and evaluation is repeated only when a node ended, as sizes depend on its files). Statuses of chunks that succeeded need not be read again while their node's file is the same.
- Gain: 100 ms to below 15 ms per refresh at 10,000 views (from the measured parts)
- Same numbers: no computed values involved. Another process changing the cache is then seen at the next full refresh.
- Effort: medium
- Verdict: do it, after 2

### 6. The gallery's thumbnails

- Now: `images.rs` decodes each photo whole, then `DynamicImage::thumbnail` makes 256 pixels of it. On 2 to 3 threads, nothing kept on disk, all thrown away when a computation ends or the project is reloaded, and photos scrolled past are still read.
- Measured, 12 MP JPEG: decoding 33 ms, `thumbnail` 51 ms, so shrinking takes longer than decoding. A box filter in one pass over the rows takes 2.6 ms.
- Proposal: (a) the box filter (20 lines) for 8-bit RGB; (b) a folder of small JPEGs keyed by path, time and length, as upstream's Meshroom has one: 0.16 ms to read one (measured); (c) drop requests not asked for in the last frame; (d) do not clear thumbnails on `reload`, whose key is the photo.
- Gain: 84 to 36 ms for a new one, 0.2 ms for one seen before. 10,000 photos scrolled through: 280 s to 120 s on three threads, then nothing (estimated from these).
- Same numbers: pixels shown differ slightly from those of `thumbnail` (the filter rounds differently). They are only looked at.
- Costs: (b) 14 KB for each photo on disk, and something that limits it
- Effort: small (a, c, d), medium (b)
- Verdict: do it (a, c, d), worth trying (b)

### 7. The features overlay reads the features of all views to show one

- Now: `features.rs:322`, `load`: all `.feat` files of all views and describers, one after the other on one thread, and again whenever the request changes; then the tracks.
- Estimated: 10,000 views of 20,000 features are 200 M features and at least 4 GB in memory, minutes of reading.
- Proposal: read the shown view's features when it is shown, and keep some tens of them; with tracks, also those of the views in the time window. The scale range of a describer, now that of all views, would be that of the views read so far.
- Gain: minutes to milliseconds until something is shown, gigabytes to megabytes (estimated)
- Same numbers: display only, but for the range of the scale slider: say so
- Effort: medium
- Verdict: do it

### 8. Loading a mesh or a cloud into the 3D view

- Now, on a thread of its own, so the window does not stop:
  - `extent` (`scene.rs:304`) sorts all points four times, to take the median of each axis and one distance.
  - `with_looks` (`scene.rs:181`) looks up every corner in a `HashMap` with SipHash.
- Measured for 5 M points: `extent` 369 ms, with `select_nth_unstable_by` 24 ms, with the axes in parallel 14 ms. For 5 M triangles: `with_looks` 629 ms, with `FxHashMap` 296 ms, with a chain of looks per point (`first[point]`, `next[look]`) 55 ms.
- Proposal: `select_nth_unstable_by(n, f32::total_cmp)`, and the chain, which needs no dependency.
- Gain: 369 to 24 ms and 629 to 55 ms (measured). For 100 M points about 8 s to 0.5 s (estimated). Reading the file remains.
- Same numbers: results asserted equal: the n-th by `total_cmp` is one bit pattern, and the vertices come in the same order.
- Costs: 25 lines, less memory
- Effort: small
- Verdict: do it

### 9. Work done in every frame that grows with the project

- `gallery.rs:73, 117, 150`: `Vec::contains` for each view, 3.7 ms for one pass over 10,000 views when all are reconstructed (measured), one or two passes each frame, and `View3d::reconstructed` makes the list each frame. A `HashSet` kept until the layers change: 0.08 ms.
- `inspector.rs:421`: whether an attribute has its default is worked out for each attribute shown in each frame, which copies all views' metadata: 6.4 ms with 10,000 views (measured) while CameraInit is selected. Move the line into the closure of `context_menu`, where it is used. `inspector.rs:300` writes a linked value as text each frame for a tooltip: likewise.
- `chunks.rs:29`: a button is laid out for each chunk, seen or not, 834 with 10,000 views (not measured): `ScrollArea::show_viewport` as the gallery has rows.
- Gain: 10 to 14 ms of a frame's 16 at 10,000 views; nothing to be seen at 300
- Same numbers: display only
- Effort: small, each a few lines
- Verdict: do it

### 10. `evaluate` copies all views several times

- Now, 72 ms at 10,000 views with nothing on disk: each node is cloned out of the map (`evaluate.rs:142`), all inputs are copied (1106) for expressions that most nodes do not have, and the text of all views is made for command line variables that no command has (480 to 509). `saved_text` evaluates once more and takes 145 ms (measured), on the interface's thread.
- Proposal: `done.remove(name)` after all are evaluated; the copy only if a description has an `enabled_expr`; variables as closures called when a template names them.
- Gain: estimated half of the 72 ms; the rest is the SHA-1 and text of each view, needed for the uid
- Same numbers: the same texts and uids; the uid tests compare with upstream's
- Effort: medium
- Verdict: worth trying, after 2 and 5

### 11. CUDA and ROCm kernels are compiled again in each process

- Now: CubeCL 0.11.4 keeps compiled kernels on disk only if `compilation.cache` is set, which is off by default. `plugins/neural/src/gpu.rs` sets it; `av-depthmap` does not. Its CUDA and HIP runtimes honour it (`cubecl-cuda/src/compute/context.rs`); the Metal and wgpu ones do not have it (wgpu passes `cache: None`), there the system or the driver may keep them.
- Estimated: the docs give 170 ms for one kernel's first compilation on Metal; CUDA not known. With one to a few seconds for each of 834 chunks, 15 to 60 minutes at 10,000 views.
- Proposal: move `cache_folder` and the configuration of `neural` to `av-gpu` and use them in both, with the build in the folder's name on Windows, as there.
- Same numbers: the same compiled program
- Effort: small
- Verdict: worth trying, by whoever has such a GPU: not measurable here, and builds with `cuda` were never tried (`gaps.md`)

### 12. ExifTool, one process for each image

- Now: `ExtractMetadata` (`process.rs:581`) starts ExifTool for each image, one after the other, twice with `insertInSfm`.
- Proposal: run them on some threads and write results and log in the views' order, stopping at the first error in that order.
- Gain: ExifTool's start is some 100 ms (estimated, not installed here), so 10,000 images take about 17 minutes, on 8 threads 2 to 3
- Same numbers: files and log the same; after an error, files of later images may be there
- Effort: small
- Verdict: worth trying, for a node few use

### 13. Waiting for programs in steps of 50 ms

- Now: `compute.rs:979` sleeps 50 ms between looks at the child: 25 ms on average for each chunk, for programs of which some take 10.
- Proposal: 2 ms at first, twice as long each time up to 50
- Gain: about 0.4 s in the 18 nodes of a small project; about a minute in 2,250 chunks (estimated)
- Effort: small
- Verdict: worth trying

## Not exact

- Levels of detail for clouds of 100 M points: all are drawn now, 1.6 GB of vertices. A subset while moving would look different. One buffer for them can also be larger than the device allows (`max_buffer_size`), which meshes are split for and clouds are not: a limit to look at, whatever the speed.
- `target-cpu=x86-64-v4` or `native`: rustc does not fuse `a * b + c` by itself, and `mul_add` rounds the same in hardware and software, so our own code gives the same bits. `faer` picks its vector width at run time, so its results may already differ between processors with AVX2 and AVX-512; a build option does not change that.

## Looked at and rejected

- **Nodes side by side:** the photogrammetry template is one chain of 18 nodes, panoramas 16 or 17 of 17; only the camera tracking and two-sided ones branch (41 nodes, longest chain 30). The long programs already use 9 to 11 of 12 cores. Two at a time would double memory for little.
- **Chunks of a node side by side:** the same, on the CPU. On several GPUs `depthMapEstimation` spreads the views itself (`on_gpus`), without a second process.
- **Another memory allocator** (jemalloc 0.5.4 tried, only in the experiment): parsing JSON on one thread 8 % slower, on 8 threads 28 % faster (58 to 42 ms), loading a scene 7 % slower than macOS's. The programs' hot loops hardly allocate. glibc and Windows not measured; there it could do more, but it is a new dependency (`mimalloc` or `tikv-jemallocator`) and needs numbers from there first.
- **Profiles:** the release has fat LTO, one codegen unit, `panic = "abort"`, `opt-level = 3`: nothing left to turn on. The bundler uses it for all packages but nightly ones.
- **Profile guided optimization:** exact (it does not touch the order of operations), but needs a training run for each system in the release and a build twice as long, for hot loops that are vectorised arithmetic. Not measured.
- **`target-cpu` on macOS:** the target's default is already the M1.
- **Start of programs:** 5.6 ms, through the worker 7.1 ms, OCIO's configuration 0.6 ms (measured).
- **Telemetry:** 0.4 ms for a run with a statistics file (measured), then a sample a second; progress is a relaxed atomic addition.
- **Threads and memory:** all large programs set up rayon by `--maxCoresAvailable`; `av_cli::memory_budget` plans with half of the memory.
- **3D rendering, uniform buffers:** drawn into a texture only when something changed.
- **Reading of logs and statistics:** only when a file's time changed, rows drawn only where seen; the tail read is limited to 16 MB.
- **`image_file` with `*`** reads a folder each frame, but only two mask nodes have such outputs.
- **SHA-1 of uids:** needed, and small beside finding 2.
- **Undo steps hold whole projects:** 2.6 ms and some tens of MB at 10,000 views; the time is no problem.
- **Files of `av-mesh`, `av-features`, `av-matching`, `av-image`:** all buffered; the USD layer was the only one that is not.

## Read

In full: `meshroom-core/src` (all but parts of `edit/clipboard.rs`, `edit/layout.rs`, `filter.rs`, `gstreamer.rs`), `meshroom/src` (all but parts of `home.rs`, `theme.rs`, `capture.rs`), `meshroom-worker`, `meshroom-plugin`, `av-cli`, `av-telemetry`, `av-system`, `av-core`, `plugins/alicevision/src/{main,lib}.rs` and its `build.rs`, `Cargo.toml`, `.cargo/config.toml`. In parts: `meshroom-cli` (end of `execute.rs` not), `tools/bundler/src/main.rs` (the build), `av-sfmdata/src/io.rs` and `usd`, `av-mvs/src/cameras.rs`, CubeCL's configuration, `openusd`'s writer.

## Not covered

- The interface was not run: no frame times of it, no uploads. The 2D viewer's conversion of EXR files (`images.rs:290`, one thread, `powf` per value) was read but not measured.
- Compilation of GPU kernels, on any backend.
- Windows and Linux: allocator, system calls, start of programs.
- Upstream's data of 1,000 or more photos: large scenes are Monstree's, multiplied.
