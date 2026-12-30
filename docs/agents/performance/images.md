# Speed-ups: images, scenes, HDR and panoramas

Part of the [speed-ups](README.md). Proposals, none of them built. Prototypes named `2-work/..` are kept as the README says. Writing USD layers through a buffer is in [meshroom.md](meshroom.md).

Measured on the M4 Pro (12 cores) with `2-work/exp` (one program per subject, no LTO, best of 3 unless said, other measurements running). "Same bits" means compared with the present code's output in the same run.

Ordered by value. In short, all with the same bits unless said:

| finding | stage | program |
| --- | --- | --- |
| Blending | 8 to 12 times | panoramaCompositing 184 s to about 25 (estimated) |
| Color conversion, sampling | 8 and 4 times | exportImages 1.4 times (measured) |
| USD with 8,000 views | 7.8 times | each program that writes a scene |
| Resizing | 3 to 12 times | panoramaSeams' reading, texturing |
| Seams | 2 to 2.5 times | panoramaSeams with many images |
| JSON scenes | 3.6 and 4 times | sfmColorizing about 2 times |
| Strips of EXR | 5.8 times | panoramaMerging, panoramaPostProcessing |
| Masks | 7.5 times | whatever reads masks |
| Bracket sampling | 2.3 times | LdrToHdrSampling about 2 times |
| Non-local means | 7 times | imageProcessing with that filter |

### Blending a panorama: only the pixels that count (panoramaCompositing)
- Now: `av-panorama/src/compose.rs` `blend`/`bands`. For each of N parts, all images near it are taken apart into 10 scales over an area of 44 MP (part 5173x4051 and 1024 pixels around), also those that no label chooses there. Each `smoothed()` before a `halved()` computes four pixels for one kept; each `doubled().smoothed()` adds zeros for three of four terms; `Chosen::at` scales the labels' coordinates again for each pixel.
- Proposal (prototype `2-work/exp/src/bin/comp2.rs`): leave out images that no pixel chooses; `smoothed_halved` and `doubled_smoothed` without the terms that are zero or dropped; labels looked up once.
- One step more (`comp3.rs`): of each image and scale, hold and compute `detail` only in the box where its weights are not zero.
- Measured, one part of a 30,000 pixel panorama of 36 images, reading not counted: 12.6 to 1.23 s and 10.2 to 1.30 s (8 to 10 times); without the last step 2.3 and 3.3 s. Half the size: 2.5 to 0.26 s. For 36 parts: about 7 minutes to 45 s. Peak memory stays high (14.5 to 13.3 GB: up to 12 images side by side, `chunks(current_num_threads())`); with less work for each, fewer at a time would do.
- `--maxThreads` is 1 by default (upstream's, for the memory), so a run without it waits: one part, half size, one thread: 20.7 to 1.68 s and 14.5 to 1.55 s (9 to 12 times). Real program, 16 images of a 12,000 pixel panorama: 184 s, 11.5 s a part, while warping takes 3.3 s and the seams 10.0: this is where a panorama waits.
- Same bits: 0 of all values differ. A sum that starts at +0.0 is never -0.0, so leaving out `+ weight * 0.0` changes nothing.
- What is left is reading: each part reads the images around it anew. Those that no pixel chooses need only their mask (the prototype did not read 7 of 15 colours); keeping the last few images, bounded by the memory, saves most of the rest.
- Effort: medium (about 90 lines). Verdict: do it

### exportImages as a whole: the parallel conversion and the new sampling
- Now, measured (release program, 41 photos, target without distortion): 13.2 s, 91 s of processor time, 3 images at a time. Per image: read 0.20 s (one thread: JPEG 33 ms, to floats 9, color 155), transform 0.17, write 0.48 (three side by side). The README's 18.9 s are for a target with distortion, which is inverted by iteration for each pixel; Meshroom's graph has none there.
- Measured with a copy of `av-image` with both changes (`exp/src/bin/export.rs`, `2-work/av-image-new`), 12 photos, 3 at a time: 3.26 to 2.37 s and 3.54 to 2.42 s (1.4 times). All files the same byte for byte.
- So estimated 13.2 to 9.5 s for the program. What remains is compression (see below).
- Verdict: do both; exportImages is the third longest step of the photogrammetry graph.

### Color conversion in parallel
- Now: `av-image/src/color.rs` `convert_packed` calls OpenColorIO's `apply` for the whole image, on one thread. It is the largest part of `read_linear_rgba` (155 of 195 ms for 12 MP), which exportImages, imageProcessing, texturing, depth maps, HDR and panorama programs start with.
- Proposal, the processor is `Sync`:
  ```rust
  let cpu = processor.default_cpu_processor();
  values.par_chunks_mut(width * channels * 16).try_for_each(|part| {
      let rows = part.len() / (width * channels);
      let mut image = PackedImageDesc::new(ImageData::F32(part), width, rows, channels)?;
      cpu.apply(&mut image);
      Ok(())
  })
  ```
- Gain, measured, 12 MP: sRGB to linear 155 to 20 ms, linear to sRGB 151 to 17, linear to ACEScg 96 to 12. For programs see "exportImages as a whole".
- Same numbers: each pixel is converted on its own; all bits compared for the three. Effort: small. Verdict: do it
- Rejected: a table of the 256 values for 8 bit images (3 to 10 ms) is not exact: the processor mixes channels, and results differ.

### Sampling: a path for places inside the image
- Now: `av-image/src/remap.rs` `sample_linear` tests each of the four pixels for being inside, in loops with `continue`. Used per pixel by exportImages, imageProcessing, panoramaWarping, exportAnimatedCamera and exportDistortion.
- Proposal: if all four are inside, the four products in the same order without tests (`2-work/av-image-new/src/remap.rs`); else as now.
- Gain, measured, 12 MP, 12 threads: 41.8 to 9.9 ms. Same numbers: all bits compared. Effort: small. Verdict: do it

### USD scenes with thousands of views: quadratic
- Now: `av-sfmdata/src/usd/write.rs` `views`, `extrinsics`, `cameras` and the ancestors make each prim with `define`, which looks through all children of the parent. The file has `define_all` for this, used only for constraints and surveys. `.usda` is Meshroom's default format, so each program that writes a scene pays: about ten in the photogrammetry graph.
- Proposal: `define_all` for `Views`, `ViewImageInfos`, `Poses`, `Ancestors` and `/Cameras` (prototype `2-work/av-sfmdata-new`, `exp/src/bin/views.rs`).
- Measured, scene without landmarks: 1,000 views 172 to 99 ms, 4,000 2.5 to 0.50 s, 8,000 9.4 to 1.2 s (7.8 times; it grows with the square, so estimated 14 to 1.5 s for 10,000, ten times over in a run).
- Same numbers: files the same byte for byte at 41, 1,000, 4,000 and 8,000 views, `.usda` and `.usdc`. Effort: small (20 lines). Verdict: do it

### Resizing: eight new pixels at a time
- Now: `av-image/src/resize.rs` `resize_with`: the sum over the two-dimensional filter (OpenImageIO's order) for one pixel at a time, with a fused multiply-add per channel that the compiler does not vectorise. Parallel over rows.
- Proposal: `many` in `exp/src/bin/res.rs`: the source places and weights of 8 neighbouring new pixels side by side, channels apart; the same fused operations in the same order for each pixel.
- Gain, measured, 12.6 MP, 12 threads, by 2, 4 and 10, Lanczos and Gaussian: one channel 6.6 to 12 times (171 to 16 ms), three 3.1 to 4.1 (204 to 50), four 4.9 to 6.3 (186 to 31). panoramaSeams shrinks four images a view: reading them is 6.2 of its 10 s, about 1.5 then (estimated). Texturing shrinks 8192x8192: about 1.1 to 0.3 s of 4.7 (estimated from the pixels). Also imageProcessing, checkerboards, `fill_holes`.
- Same numbers: all bits compared. Costs: 40 lines. x86 without FMA calls a function for `mul_add` either way; there it was not measured.
- Effort: small. Verdict: do it

### panoramaSeams: reading
- Measured, release program, 16 images, 12,000 pixels, labels 3,000: 10.0 s, of which 6.2 s reading and shrinking and 3 s cutting (without the changes above). `plugins/alicevision/src/programs/panorama_seams.rs` shrinks four images for each view with Lanczos: weights, colours, and the mask twice (once for the nearest image, once for the graph): keep it, a byte a pixel at the labels' size.
- With `resize_with` as above (one channel 10 times, three 4 times faster) the 6.2 s become about 1.5 (estimated).
- Same numbers: the same mask. Effort: small. Verdict: do it

### Moving seams: skip what cannot change, and images far apart at once (panoramaSeams)
- Now: `av-panorama/src/seams.rs` `improve`/`expand`: up to 10 rounds over all images at each scale, one after the other; most of the time is the maximum flow of `cut`, on one thread. An image is computed again even if nothing around it changed since it last had no effect, and the last round changes nothing at all by definition.
- Proposal: (a) `expand` depends only on the labels in the image's region (3 pixels more on each side). Keep them after an expansion that left them as they were; if they are the same the next time, take the last cost. (b) Order the images in waves: an image goes after all earlier ones whose region meets its own (also a turn farther on); those of a wave run in parallel on copies of their part. Prototypes: `2-work/exp/src/bin/seams.rs` (`SKIP=1`) and `seams2.rs`.
- Gain, measured, made-up scene, 36 images of 700x500 in labels of 3000x1500: 32.1 s now, 16.3 s with (a), 12.7 s with both. With 16 images the real program spends 3 of its 10 s here (12,000 pixels wide; labels are at most 3,000 wide by default), so it matters with many overlapping images. 15.9 s (summed over threads) of the 12.7 s run are the flow; the faster flow of [dense.md](dense.md) (exact part 1.2 times) would come on top.
- Same numbers: labels have the same checksum in all three, also on one thread.
- Costs: the labels around each image twice (some MB). Effort: (a) small, (b) medium. Verdict: (a) do it, (b) worth trying

### Scenes as JSON: landmarks on all cores, without a tree of values
- Now: `av-sfmdata/src/io.rs` and `json/`: text to `serde_json::Value`, then to the scene; back the same way; one thread. Linear, but each number is a string of its own in memory in between.
- Proposal: find the ranges of the elements of `structure` in the bytes, parse each alone in parallel, the rest as now; write landmarks as text directly, in chunks in parallel (`exp/src/bin/scene.rs`, 60 lines for both; the prototype's reader stops at bad input, the real one has to fall back to today's way for the error).
- Gain, measured, 41 views and 79,000 landmarks, 107 MB: load 474 to 131 ms (3.6 times), save 484 to 122 ms (4 times; the text takes 17 ms, the rest is writing). `sfmColorizing` loads and saves in 1.0 of its 1.2 s: about 0.5 s then (estimated); `sfmTriangulating` 1.5 to 0.8. A scene of 6 M landmarks: about 36 to 10 s each way (estimated, linear). Only where scenes are `.sfm`; Meshroom's default is `.usda`, loaded in 16 ms.
- Same numbers: scene equal, bytes of the landmarks in the file equal. Effort: medium. Verdict: do it

### Reading panoramas in strips: the last step on one thread (panoramaMerging, panoramaPostProcessing)
- Now: `av-image/src/strips.rs` `read_rows` unpacks blocks in parallel, then puts every value into its pixel on one thread, each through `read_samples` and a `Result`.
- Proposal (`2-work/av-image-new/src/strips.rs`): find each row's block, then rows in parallel, each channel as a slice of 2 or 4 byte pieces.
- Measured (`exp/src/bin/strips.rs`): 16,384x8,192: 1.30 to 0.22 s (5.8 times). `finish` took 1.72 s without filling and 3.52 s with it (which reads twice), so it becomes about 0.65 and 1.35 s (estimated); 3.4 times that at 30,000 pixels: 12 to 4.5 s, compression of the output not counted.
- Same bits (all compared). Effort: small. Verdict: do it

### Masks: a power function for every pixel
- Now: `av-image/src/pixels.rs` `read_mask`: `to_rgba32f`, then `to_linear` (a `powf`) three times for each pixel, on one thread. Used for each image's mask in feature extraction, exportImages, meshing and others.
- Proposal: for 8 bit gray, or RGB with equal weights looked up, a table of the 256 values made by the same functions; for gray, of the answer itself.
- Measured, 12 MP gray PNG: 307 to 41 ms, of which 37 are decoding (`exp/src/bin/small.rs`). Same answer for each pixel. With 1,000 masked photos of 12 MP: 270 s of processor time less in each program that reads them. Three color channels: a table of `to_linear`, then `weigh`, not measured.
- Effort: small. Verdict: do it

### Sampling brackets for the response (LdrToHdrSampling)
- Now: `av-hdr/src/sampling.rs`. (1) `even_runs` shares out rows of blocks: 245 pixels high, so 13 tasks for 12 MP on 12 threads, nearly two rounds. The variances are computed also where `usable_run` finds nothing. (2) `choose` sorts all candidates for each exposure and channel (9 times 8.7 M numbers), and each large group again by column. (3) `shuffle_start` draws a number for each candidate, which has to stay so.
- Proposal (`exp/src/sampling_new.rs`): (1) blocks as tasks, `usable_run` first; (2) candidates listed once by column, shared out into a list per value in parallel; only small groups are sorted back by row.
- Measured, 3 brackets of 12 MP: 1.64 to 0.72 s (2.3 times). Of the rest 0.55 s are the draws on one thread. Merging takes 0.07 s, reading a bracket 0.2 s. The program, estimated: 1.9 to 1.0 s a group.
- Same numbers: 315,045 samples equal, same order. Effort: small. Verdict: do it

### Non-local means: tiles that fit the cache (imageProcessing)
- Now: `av-image/src/filters/non_local_means.rs` `denoise`: bands of 64 rows over the whole width, 441 times over 4 MB of sums per thread, more than the cache; 14.7 s for one 12 MP photo at OpenCV's usual sizes (7 and 21), by far the slowest step of the program.
- Proposal (`exp/src/bin/nlm.rs`): the bands cut into tiles 256 wide, and the inner loop split into the running sum with its table, and two loops over plain slices that the compiler vectorises.
- Measured, 3 MP: lightness 1.22 to 0.17 s, colors 1.39 to 0.20 (7 times). So 14.7 to about 2 s for 12 MP (estimated).
- Same numbers: whole numbers only; all pixels compared. Effort: small. Verdict: do it
- GPU: the same whole numbers would come out, and only 36 MB go in and out, so this is the one filter where the transfer costs nothing; but after this change it is 2 s and an option that is off by default. Not now.

### Programs that take one image after the other (exportAnimatedCamera, panoramaWarping, HDR)
- `exportImages` and `imageProcessing` have 3 images side by side; `export_animated_camera.rs` `write_undistorted`, `panorama_warping.rs` `draw` and `ldr_to_hdr_merge.rs` do one at a time.
- Measured with exportImages' work, 12 photos: one at a time 5.39 s, three 3.57 (1.5 times); with parallel color and sampling 3.04 and 2.44 (1.25 times); six at a time gain nothing more. All files the same.
- Proposal: the loop of `image_processing.rs:788` (a counter, `concurrent` scopes, bounded by the memory) as a function in `av-system`, used by all five. Results do not depend on the order. HDR groups of 3 brackets of 12 MP hold 0.6 GB each: two at a time.
- Effort: small. Verdict: do it, after the parallel color conversion, which gives most of it

### Image pyramids for warping: compute only the pixels that are kept (panoramaWarping)
- Now: `av-panorama/src/warp.rs` `Pyramid::new`: `smoothed()` of the whole level, then `halved()`.
- Proposal: `smoothed_halved` of the finding on blending. Measured, 12 MP: 62 to 8.6 ms, all bits the same. Of an image's roughly 0.8 s (30,000 pixel panorama, measured in parts: read 0.20, pyramid 0.07, regions 0.05, draw 0.20, write 0.28) it, the color conversion and the sampling take away about 0.25 (estimated).
- Effort: none, once the function is there. Verdict: do it

### cameraInit: not the reading, but a camera the database does not have
- Measured, release program, 5,000 photos (links to Monstree's 41, in the disk cache): 1.05 s on one thread. Reading metadata in parallel is worth it only for slow disks or network shares (`av-ingest/src/views.rs` `add_views`: `read_spec` for all views first, in parallel, then the identifiers in order).
- `av-image/src/sensor_db.rs` `find` normalizes the whole database twice for each photo whose camera is not in it: 1.7 ms each, so 17 s for 10,000 photos (measured each, multiplied); for one that is in it 0.07 ms. Keep the answers by `(make, model)`, or the normalized names from `parse` on. `number_in_name` compiles its pattern for each photo: 0.075 ms, a `LazyLock`.
- Same numbers: the same function's answer. Effort: small (10 lines). Verdict: do it

### Compressing EXR with a faster zlib
- Now: the crate `exr` compresses with `miniz_oxide`, level 4: 85 of the 163 ms that a 12 MP half float image takes on 12 threads (`exp/src/bin/img.rs`), about 1 of 2.2 s of processor time an image in exportImages.
- Measured on the same prepared lines: `zlib-rs` level 4 65 ms and the same 44 MB, level 2 49 ms and 45 MB, level 1 28 ms and 50 MB.
- Proposal: `flate2` with `zlib-rs` (both already in Cargo.lock; as a direct dependency of `av-image` it needs the user's consent), the chunk made in `write.rs` instead of by `compress_to_chunk`: separate the bytes, take differences, compress, `CompressedBlock::ScanLine`; about 40 lines.
- Gain, estimated: writing 163 to 125 ms (level 2), exportImages another 1.1 times. Same pixels, other bytes in the file. Verdict: worth trying

### Video on Linux and Windows: converting frames
- Now: `av-video/src/yuv.rs` `convert` (GStreamer, Media Foundation; macOS does it itself): one thread. Measured 4K: 79 ms a frame, HDR 278 ms.
- Proposal: rows in parallel (`exp/src/yuv_new.rs`; it needs `rayon` in `av-video`, already in the workspace): 15 and 32 ms. Same bytes.
- Gain: `keyframeSelection` reads blocks on all threads already (`selection.rs:509`), so there it only helps where one decoder is the limit; where frames are read one after the other, 5 to 9 times for the conversion. Effort: small. Verdict: worth trying

### RAW to 8 bits and to gray
- `read_rgb` and `read_gray` turn developed RAW pixels to sRGB on one thread (`pixels.rs`): 129 to 18 ms for 12 MP in parallel, same bytes; 0.5 s of 45 MP. Developing itself is parallel (0.07 to 0.54 s, `docs/agents/images.md`). Effort: two words. Verdict: do it

## Rejected
- GPU for exportImages' transform: 25 to 56 ms on the CPU for 12 MP, 10 less with the new sampling; the 194 MB in and 194 out alone take about as long. Decoding and compression, which cost more, stay on the CPU.
- GPU for blending: the area of one part is 44 MP at 16 bytes and 10 scales, for each of 8 images; after the change the CPU takes 1.2 s a part and reading the files counts as much. The sums on the GPU would differ by rounding (fused operations), for little.
- Directions of a panorama's pixels from tables of sine and cosine: 8.0 to 2.7 ms for 8 MP, exact, but nothing beside the camera model and sampling.
- The map without the target's `back_project`: exportImages has that shorter path already.
- Merging HDR brackets: 71 ms for three of 12 MP, against 0.2 s for reading and as much for writing.
- Drawing HDR samples on several threads: the generator draws for every candidate (`shuffle_start`), 0.2 s an exposure, and may draw again, so its state after a group is not known ahead.
- PLY and Alembic scenes: 79,000 landmarks are written in 4 to 44 ms and read in 8 to 25, linear; 8,000 views in 0.15 s.
- Encoding JPEG (134 ms) and PNG (82 ms) for 12 MP on one thread: images run side by side, or there is one.
- Median (0.4 to 0.9 s for 12 MP), bilateral (0.46 s), CLAHE and sharpening (below 0.07 s): parallel already, off by default.
- HDR calibration: three channels in parallel already, small matrices; not measured.

## Not exact
- Taking each image of a panorama apart into its scales once for the whole panorama, not again for each part: about 8 times less work again, but `feather` and the scales start at the part's borders, so pixels near them would change. Upstream works in parts as well.
- A resize in two passes, columns then rows: 5 times fewer operations, but another order of sums.

## Read
In full or nearly: av-panorama (compose, raster, feather, seams, finish; warp from line 75), av-hdr (merge, sampling, calibration, curve), av-image (remap, resize, rgba, pixels, color, linear, map, strips, write from line 200, filters.rs, non_local_means, bilateral, sensor_db), av-imageproc, av-video (yuv, turn, macos from line 90, part of lib), av-sfmdata (usd/write, io, ply), av-ingest/views, av-sfm/colorize; the programs exportImages, exportAnimatedCamera (images), HDR (sampling, calibration, merge), panorama compositing, seams, warping, merging, post-processing. Measured as built programs: exportImages, cameraInit, panoramaWarping, panoramaSeams, panoramaCompositing.

## Not covered
- Not read: av-alembic and av-sfmdata's abc, json and usd readers (only measured), av-video's GStreamer, Media Foundation and fallback parts, av-image's heif, clahe, lab, metadata and lens profiles, av-panorama's circle, head and contact_sheet, av-ingest's scans, features and most of intrinsics; exportDistortion, mask programs, panoramaInit, panoramaEstimation and panoramaPrepareImages only looked through for loops over images.
- Not measured: decoding video, HEIF and RAW (no such files here; RAW figures are from the docs), panoramaMerging and panoramaPostProcessing as programs, anything on x86, Linux or Windows, peak memory of exportImages with the changes.
- No panorama of 30,000 pixels was at hand: its figures are from made-up images of that size (blending) or multiplied from 16,384.
- Everything was run beside other work; ratios are from single runs with both variants.
