# Speed-ups: features, matching, reconstruction, calibration

Part of the [speed-ups](README.md), which has the resection and the descriptor search on the GPU. Proposals, none of them built. Prototypes named `1-work/..` are kept as the README says.

Experiments: `1-work` (`cargo run --release --bin matching|small|flows -- ../run1`, and `ws/ba`, a workspace copy with a changed av-solver). M4 Pro, other work running beside; variants always compared in one run, bits compared with the present code.

### KdForest: nodes of 8 bytes, a four-way heap, an end at the first branch that is too far
- Now: `crates/av-matching/src/search/kdtree.rs:167-261`. A node is an enum of 12 bytes, branches go through `BinaryHeap<Reverse<Branch>>` with a comparison by `total_cmp` and then by node, and once the queue's least distance is above the second best the queue is still emptied one by one. All threads. ANN_L2 is 24.7 s of featureMatching's 44.4 s (Monstree, 820 pairs, 20,000 features).
- Proposal (whole code: `1-work/src/kd.rs`):
  ```rust
  struct Node { value: u32, link: u32 }          // link = above << 7 | dimension; 0: leaf of point `value`
  // queue: u64 = distance bits << 32 | node, in a 4-ary min-heap: same order as (distance, node)
  if s.second < distance { break; }              // everything left is as far
  let near = select_unpredictable(difference < 0.0, below, above);
  ```
- Gain: measured, 8 pairs of real images, one thread, twice: 13.5-16.3 us -> 7.2-8.4 us a query, 1.9 times. Program: 24.7 -> about 13 s, featureMatching 44 -> 32 s alone. Same factor for large jobs (search is linear in pairs).
- Same numbers: distances are sums of squares, never negative or NaN for bytes, so their bits order as the values; ties go by node as before. All 160,000 queries gave equal index, best and second.
- Costs: `above << 7` allows 2^25 nodes: 4 million features in one image (4 trees); above that fall back to the present node or use 64 bits. The generic `Element` must keep floats (distances may be a rounding below 0: clamp as now or keep the present comparison there).
- Effort: small. Verdict: **do it**

### Fundamental matrix: errors over plain fields
- Now: `crates/av-multiview/src/kernels.rs:174` (`error`) through the default `errors` of av-robust: per point a `match`, `f * x.push(1.0)` and two norms on nalgebra types; not vectorised. Pairs run in parallel, so all cores are busy: 19.7 s of featureMatching.
- Proposal: `PlanarKernel` keeps `x0, x1, y0, y1: Vec<f64>`, `errors` is overridden per problem:
  ```rust
  for k in 0..n {
      let l0 = a * x0[k] + b * x1[k] + c * 1.0;
      let l1 = d * x0[k] + e * x1[k] + g * 1.0;
      let l2 = h * x0[k] + i * x1[k] + j * 1.0;
      let p = l0 * y0[k] + l1 * y1[k] + l2 * 1.0;
      out[k] = p * p / (l0 * l0 + l1 * l1);
  }
  ```
- Gain: measured on 28 real pairs, 50,000 iterations allowed, one thread: errors 2.19 -> 0.28 s (7.8 times), ACRANSAC in all 4.34 -> 2.43 s (1.8 times). What is left: bound without sorting 1.35 s, seven point fit 0.79 s.
- Same numbers: 28 of 28 pairs equal in inliers, model bits and threshold bits.
- Effort: small. Verdict: **do it**

### SIFT and DSP-SIFT: extrema, gradients and descriptor window in loops that vectorise
- Now (one thread per row or feature, all cores busy; featureExtraction 14.4 s at 10 cores):
  - `vlfeat/sift.rs:271` (`detect`) and `covdet.rs` (`extrema_in_row`): each pixel compares with its 26 neighbours through an iterator of offsets.
  - `imopv.rs:98` (`polar_gradient`) calls `math::polar`, which has a `while` loop and an early return, for each pixel of every level.
  - `sift.rs:432` (`describe`): 9 or more `f64` steps, a table and 8 bins with a test each, for every sample of the square around the window, though a good part of the samples reaches no bin.
- Proposal (code in `1-work/ws/crates/av-features`, flags 4, 2, 16):
  ```rust
  // extrema: 64 pixels at once against 6 neighbours, no early exit; only what passes is tested against all 26
  let high = (v >= t) & (v > l[k]) & (v > r[k]) & (v > up[k]) & (v > down[k]) & (v > below[k]) & (v > above[k]);
  // polar: the angle is from about pi to 3 pi, so at most one turn is taken off
  let angle = if angle > TURN { angle - TURN } else { angle };   // and `if squared < 1e-8 { 0 }` as a selection
  // descriptor: nx, ny for 32 samples at once, then
  if binx < -3 || binx >= 2 || biny < -3 || biny >= 2 { continue }  // before angle, weight and table
  ```
- Gain, measured, 12 MP photos, one thread, two photos (s): SIFT: extrema 0.46-0.60 -> 0.07; gradients 0.24-0.30 -> 0.06; descriptors 1.67-2.54 -> 1.10-1.20; an image 2.7-3.7 -> 1.5 (1.8 to 2.4 times). DSP-SIFT: detection 0.33 -> 0.09, orientations 1.07 -> 0.77, descriptors 1.76 -> 1.10; an image 3.35 -> 2.15 (1.55 times). featureExtraction estimated 14.4 -> about 8 s; linear in the photos.
- Same numbers: positions, scales, orientations and descriptors equal in all bits for 10 photos each with sift, dspsift and sift_upright on 12 threads (0.354 -> 0.210, 0.492 -> 0.363, 0.297 -> 0.167 s a photo).
- Costs: 100 lines; the threshold in `f32` is the next one up where it rounds down (as the comparison in `f64`).
- Effort: small. Verdict: **do it**

### SIFT describes three to four times the features it keeps
- Now: `sift/plain.rs:43-53`: with the default `Static` choice every keypoint of every octave is described, then `final_choice` keeps 20,000: 63,000 and 83,000 were described for two photos of Monstree. The choice uses position, scale and peak only. (DSP-SIFT chooses first.)
- Proposal: find and orient all octaves first, choose, then describe the chosen by octave. The octaves are now computed in place, so either the Gaussian levels of all octaves are kept (a third more memory: about 100 MB for 12 MP) and the gradients made again (0.06 s with the finding above), or the features of an octave that cannot be among the last any more are not described. An orientation without a descriptor (keypoints on the last row, `descriptor` gives `None`) has to drop out before the choice, by the same test.
- Gain: measured in a simple form that runs the pyramid twice (flag 32 with the finding above): one thread 1.44-1.46 -> 1.13 s a photo; with 12 threads, where memory is the limit, no gain in that form (0.19 s), and `sift_upright` even loses (0.148 -> 0.170). With the pyramid kept or the gradients made again, estimated 1.45 -> 0.8 s on one thread, from what orientations and pyramid take; not run. So with the finding above up to 3 times in all; featureExtraction with sift estimated 14.4 -> 5 to 7 s.
- Same numbers: features, order and descriptors equal in all bits: 8 photos each for sift and sift_upright (`Static`), one with `NonExtremaFiltering`, two with `GridSort`. The other choices were not run.
- Effort: medium. Verdict: **do it**, after the finding above; measure with all threads, since only the form that keeps the levels gains there

### Expanding a large scene: what surrounds the solver is serial and goes over the whole scene each round
- Now: after each group of views (at most 30) and each repeated adjustment, on one thread: `local.rs:88` counts the shared landmarks of every pair of views in a `BTreeMap<(view, view), usize>` anew; `filters.rs:18` projects every observation of the scene; `filters.rs:90` counts all observations by pose. The local strategy keeps the solver small, these three keep growing: quadratic in all.
- Measured (`1-work/ws`, `rounds`, Monstree's scene copied, intrinsics settled, ms a round):

| poses / landmarks | local solve | `local::states` | far observations | narrow | unsupported | building the problem and back |
| --- | --- | --- | --- | --- | --- | --- |
| 41 / 79,000 | 98 | 24 | 61 | 10 | 6 | 23 |
| 410 / 790,000 | 95 | 330 | 630 | 110 | 80 | 58 |
| 1,025 / 1.97 M | 100 | 900 | 1,600 | 280 | 215 | 120 |

- Proposal:
  ```rust
  // counting: chunks of 16,384 landmarks -> sorted (pair, count) runs, merged
  landmarks.par_chunks(16_384).map(|l| { /* push a << 32 | b */ pairs.sort_unstable(); run_lengths(pairs) }).reduce(Vec::new, merge)
  // far: observations in parallel, then drop the emptied landmarks
  let removed: usize = landmarks.par_iter_mut().map(|(_, l)| { let n = l.observations.len(); l.observations.retain(..); n - l.observations.len() }).sum();
  ```
  Better for the filters: only landmarks that the last adjustment moved, or that a moved pose or intrinsic sees, can have become outliers; all others were judged with the same numbers before. `States` says which.
- Gain: measured: counting 587 -> 61-64 ms, far 1,610 -> 250 ms (1,025 poses); 630 -> 95 ms (410); 61 -> 10 ms (41: about 2 of the 40 s of Monstree over 40 rounds). A round at 1,025 poses 3.2 -> about 1.3 s, with skipping what did not move about 0.6 s. Estimated for 1,000 photos (35 groups, 1.5 adjustments each, on average half the scene): 80 -> 15-30 s. For 10,000 photos (350 groups): 2.3 hours -> 15 to 40 minutes.
- Same numbers: whole numbers and per-observation tests without sums. Pairs and counts equal; with the poses shifted, the same 1,954 / 19,540 / 48,850 observations removed and the scenes equal.
- Costs: 100 lines. The skipping needs care with poses given to several views.
- Effort: small (parallel), medium (skipping). Verdict: **do it**

### checkerboardDetection: growing boards searches all corners for every cell
- Now: `crates/av-calibration/src/checkerboard/grow.rs:75-90` (`nearest`) and `:200-204` (`grow_up`): a board is grown from every corner (`useAllSeeds` is the default), and each cell of each step looks at all corners of the image. Seeds are parallel. Photos with texture have 4,000-10,000 corners and more: 12 photos of Monstree take 112 s, 1,011 s of processor time.
- Proposal (`1-work/ws/crates/av-calibration/src/checkerboard/grow.rs`, `Field`): corners in cells of a grid, about two each. For three evenly spaced corners a, b, c the place `p = 2b - a` is searched ring by ring; at distance r from p the unevenness is at least `r / (r + 2|b - a|)`, so the search ends when the best is below that for the next ring. `nearest` likewise by distance. Equal values go to the lower index, as `min_by` does.
- Gain: measured, 6 threads, growing: 10,277 corners 6.43 -> 0.62 s; 4,400 with a board drawn in 1.27 -> 0.10 s; whole photo 7.5 -> 1.7 s, 2.0 -> 0.9 s.
- Same numbers: the list of all grown boards (before merging and filtering) and the final result are equal on 7 images (4 photos, full size or a part, four of the images with a board drawn in), default settings; the bound has a margin of 1e-9 and a millionth of a pixel for rounding.
- Effort: small. Verdict: **do it**
- Also in `corners.rs:209-222` and `:240-248`: every find is compared with all others (10,000 squared, one thread). A map from squares of 5 (2) pixels to the points in them gives the same list: 0.03-0.1 s and 0.05 s less a photo, measured, results equal. With both the photos of the program go from 7.3 -> 1.4 s and 10.1 -> 1.7 s at 6 threads; the 12 photos from 112 s to about 20 s (estimated). Of what stays, 0.55 s are the two smaller copies of the image (`resize_with`, Lanczos, in av-image).

### Cholesky of the reduced camera system on all threads
- Now: `crates/av-solver/src/schur.rs:444-463`: `Par::Seq`, O(cameras³). A copy to column order by `Mat::from_fn` before it, also serial.
- Proposal: faer's `rayon` feature (no new dependency, rayon is there), `Par::rayon(0)` for `cholesky_in_place` above an order of about 1,000, the copy by `par_chunks_mut`. **The solve after it stays `Par::Seq`**: with a parallel solve the results did change (measured), the factor alone did not.
- Gain: measured, 410 poses, 790,000 landmarks, 3 iterations: 0.34 -> 0.08 s of 4.5 s. Order 4,000: 0.44 -> 0.11 s. It is cubic: at 3,000 poses (order 18,000) estimated 40 s an iteration -> 5 to 6 s.
- Same numbers: whole adjustment equal in bits (poses, landmarks, intrinsics, cost) with 6 and 12 threads; factors of orders 600, 2,000, 4,000 equal for 2, 6, 8, 12 threads. faer multiplies through another crate on x86 (private-gemm-x86): to be tested there before it is switched on; a test that compares the factor of `Par::Seq` and `Par::rayon(n)` belongs into av-solver.
- Effort: small. Verdict: **do it** (matters above about 300 views)

### Tracks of large scenes: nodes sorted and looked up in parallel
- Now: `crates/av-matching/src/tracks.rs:52-115` on one thread: sorts (view, type, feature) of both ends of all matches, then a binary search over all nodes for each end.
- Proposal (`1-work/ws/ba/src/bin/tracks.rs`): lists of pairs in parallel into nodes, `par_sort_unstable`, `dedup`; ends looked up in parallel, each only among the nodes of its view; the joining stays serial (its order gives upstream's numbers); the members of each root in parallel.
- Gain: measured: 570,000 matches 103-111 -> 18-23 ms; 14.2 M matches (Monstree's 25 times, about 1,000 photos) 3.2-3.7 -> 0.49-0.63 s, 6 times. 10,000 photos estimated 40 -> 6 s.
- Same numbers: tracks and number of dropped ones equal. Whole numbers only.
- Costs: 8 bytes a match more while it runs, less than the nodes. Reading the one file of matches (`matches::parse`) is serial too, 22 ms for 570,000: 0.5 s for 1,000 photos.
- Effort: small. Verdict: **do it** (large jobs only)

### ACRANSAC's table of binomials is quadratic
- Now: `Tables::new` calls `log_combination(k, n)` for every k, each a sum of up to n/2 terms, at every call of `acransac`.
- Proposal: a running sum, the same additions in the same order (C(n,k) for k <= n/2 is a prefix of the next one):
  ```rust
  for k in 1..=n / 2 { sum += log10[n - k + 1] - log10[k]; out[k] = sum; out[n - k] = sum; }
  ```
- Gain: measured: n = 3,000 2.1 ms -> 0.006 ms; 20,000 71 -> 0.02 ms; 50,000 444 -> 0.04 ms. Nothing for Monstree's pairs (0.01 s of 2.4 s), but a resection with 20,000 matches pays 71 ms, one with 50,000 0.44 s, and so does each pair of dense features (nodal, panorama, HIGH/ULTRA presets).
- Same numbers: all entries equal in bits for n = 8, 9, 100, 401, 3,000, 20,000, 50,001.
- Effort: small (8 lines). Verdict: **do it**

### Relative poses: ray errors over plain fields, and no arcsine beyond the threshold
- Now: `kernels.rs` (`RayKernel::error`): normalising and `asin` for every point and model. relativePoseEstimating 3.3 s of Monstree at 11.4 cores (pairs in parallel).
- Proposal: the products and the norm in one loop over all points (same order of operations), then `asin` only where the sine is within that of the threshold (times 1 + 1e-9), infinity elsewhere: `acransac` never looks at an error above `max_threshold`, neither when it counts nor in `best` nor in the bound. `errors` needs the limit, so `Kernel::errors(model, limit, out)`.
- Gain: measured, 409 pairs, 12 threads, two rounds: errors 5.7-6.4 -> 1.6 s of processor time (3.7 times), of it the loop alone 2.1 s; the stage 1.60-1.75 -> 1.41-1.51 s (noisy). The five point fits (5 s) and the scoring stay. About 0.5 s of 3.3 for the program.
- Same numbers: 348 poses equal in all bits (rotation, translation, score, largest error).
- The same rewriting fits `EssentialKernel` and `SphericalKernel` (sums and one division, as the fundamental matrix: about 7 times expected for the errors, not run). `RotationKernel` is `atan2` for each point: nothing to gain without the limit.
- Effort: small. Verdict: **do it** together with the fundamental matrix

### Bundle adjustment: loops over the Jacobian on all threads, shared cameras apart
- Now: `crates/av-solver/src/minimize.rs:109-188`: gradient, column squares, scaling and the model's cost go over the whole Jacobian on one thread. `schur.rs:409-442`: one task for each kept block, so the intrinsics and the distortion, which every observation has, are one long task each. Bundle adjustment is 7.6 of sfmExpanding's 39.8 s, and most of what is left of it after the resection ([README](README.md)).
- Proposal (code in `1-work/ws/crates/av-solver`): gradient and squares per parameter block through the lists `Reduced` already has (`over_columns`; each sum in the order of the residual blocks, so exact); scaling and model by chunks of residual blocks; what a shared camera has with a pose is computed in the pose's task (same terms in the same order, `assemble2`), the shared blocks keep only what they have with each other.
- Gain, measured, 3 iterations, 12 threads, stages in seconds:

| | 41 poses, 307,000 obs. now | changed | 410 poses, 3.07 M obs. now | changed |
| --- | --- | --- | --- | --- |
| gradient, squares, scaling | 0.07 | 0.06 | 0.74 | 0.62 |
| model | 0.04 | 0.01 | 0.33 | 0.06 |
| assembling | 0.15 | 0.13 | 1.54 | 1.3 |
| Cholesky (finding above) | 0 | 0 | 0.33 | 0.08 |
| whole solve | 0.40 | 0.35 | 4.6 | 3.6 |

  So 1.15 to 1.3 times, less than hoped. What is left is one ordered sum over every observation for the intrinsics and one for the distortion: 0.14 s a pass for the gradient, 0.3 s for assembling, each on one thread, 45 to 100 ns per observation. A fixed order of additions allows about 10 ns. A pass that packs 2 x (columns + residual) of the shared blocks in parallel by windows of 64,000 observations and then only adds could get there: estimated whole solve 4.6 -> 2.5 s, not tried. Once the local strategy holds settled intrinsics (over 100 poses), there are no shared blocks and this part is gone.
- Same numbers: poses, landmarks, intrinsics and cost equal in all bits, 1, 6 and 12 threads.
- Program: sfmExpanding with the resection fixed about 11 s, of it 7.6 s here: 1 to 1.5 s less.
- Effort: medium (150 to 250 lines). Verdict: worth trying; the model and the scaling (30 lines) **do it**

### ACRANSAC's bound in loops that vectorise
- Now: `Scorer::lower_bound`, `crates/av-robust/src/acransac.rs`: bins by `to_bits() >> 48` with three branches per error, then the NFA of each rank. After the finding above it is the largest part of the fundamental matrix (1.35 of 2.43 s).
- Proposal: `quick_bound` in `1-work/src/ac.rs`: minimum and maximum in 8 lanes, clamped keys instead of branches, the NFA per bin in 8 lanes with the least kept.
- Gain: measured, only 1.35 -> 1.21 s; ACRANSAC 2.43 -> 2.27 s (7 %).
- Same numbers: the value is the same (a minimum does not depend on the order), results 28 of 28 equal.
- Effort: small. Verdict: worth trying after the two above, not before.

### Checkerboards: cone and smoothing filters over widened rows
- Now: `crates/av-calibration/src/checkerboard/corners.rs:156-188` (`coned`) and `:125-150` (`smoothed`): the position is limited to the image for each of the 81 (7) products, so nothing is vectorised.
- Proposal (`1-work/src/board.rs`): repeat the row's ends in a buffer, then 16 pixels side by side, products in the same order.
- Gain: measured, 4032 x 3024, one thread: cone 315-376 -> 75 ms, smoothing along rows 63-68 -> 22-28 ms. About 0.35 s of processor time a photo.
- Same numbers: equal bits. Effort: small. Verdict: worth trying, after the finding on growing boards

### Views that look alike (imageMatching): queries in parallel
- Now: `crates/av-matching/src/image_matching.rs` (`similar`): one loop over the views on one thread; the descriptors' words are found in parallel. 41 views: the whole program 0.08-0.5 s.
- Proposal: `queries.par_iter().map(..).collect()`, then insert in order.
- Gain: estimated from the loop's sizes only: nothing at 500 descriptors a view, 40-80 s -> 5-8 s for 10,000 views with all 20,000.
- Same numbers: by reasoning; each query only reads. Not run. Effort: small. Verdict: **worth trying** for 1,000s of views

### Choosing the next views (sfmExpanding): a list by track number
- Now: `crates/av-sfm/src/expand.rs` (`choose`): each group looks up every track of every waiting view in two B-trees.
- Proposal: one byte per track number, "has a landmark", kept while landmarks come and go.
- Gain: estimated 0.25 s a group at 1,000 waiting views, so 10-20 s of a run with 2,000 views; nothing for 41.
- Same numbers: by reasoning, whole numbers only. Not run. Effort: small. Verdict: **worth trying** with the finding on large scenes

### Matching from known poses: the line test over blocks
- Now: `crates/av-matching/src/geometry/guided.rs:85-106`: every feature against every other one, a branch each. Features in parallel within pairs in parallel. Used with `matchFromKnownCameraPoses` (and the same loop shape in `by_transfer`).
- Proposal (`1-work/src/guided.rs`): coordinates as two lists, 64 tests at a time into bytes, then only the set ones, in order.
- Gain: measured on one thread, 20,000 x 20,000 features: 168-179 -> 128-130 ms a pair (1.3 times); the rest is the distances. Monstree's pairs: about 5 s of processor time saved in all.
- Same numbers: matches equal (4 runs, 2 pairs, one made-up F). Effort: small. Verdict: **worth trying**, only for this option

### Optical flow of keyframe selection
- Now: `crates/av-keyframe/src/flow.rs`, frames in blocks on all threads (`selection.rs`, `score`), so all cores are busy. 720 x 405 (the default width): 0.85 s a pair of frames on one thread, 12 at once 1.14-1.18 s: about 10 frames a second, 1,000 frames 100 s, 10 minutes of video 25 minutes. 80 % is `relax` (over-relaxation, already vectorised), 10 % the equations, 4 % the derivatives.
- Tried: relaxation as a wave front (each half round a row behind the one before, so that rows stay in the cache): exact, but 5 to 15 % slower alone and with 12 at once. Not worth it.
- Rejected: multiplying by 1 / a instead of dividing (other rounding); keeping a frame's scales for the next pair (about 3 %).
- Proposal: GPU. Red-black over-relaxation has no order within a colour, all steps are over a grid. One kernel each for the equations, smoothness and relaxation (`av-depthmap`'s frame for CubeCL), about 100 scales x 5 x 50 half rounds = 25,000 small dispatches a pair, so several half rounds go into one submission; small scales stay on the CPU.
- Gain: estimated from arithmetic: 1.3e9 pixel updates x 30 operations = 40 GFLOP a pair, at 1 TFLOPS achieved 0.04 s against 0.1 s for all 12 cores; with the overhead of the dispatches perhaps 1.5 to 2 times on this Mac, 5 to 10 on a large card. Not measured.
- Numbers: single precision on both; without fused operations and with exact division the same, otherwise rounding. Only the median length of a cell is used: test that `scores.csv` differs by less than 0.01 pixel in motion and that the frames chosen are the same.
- Effort: large. Verdict: worth trying only if long videos matter

### Fundamental matrix of pairs that do not overlap: 50,000 samples, all of it fitting
- Measured: a pair with 114 matches and no model runs all 50,000 samples: 365 ms, of it 220 ms the seven point fits (faer's SVD, 4.4 us each), against about 5,000 samples and 40 to 480 ms where there is a model. Plain fields (above) bring it to 291 ms only. No exact way was found: the null space comes out of the SVD's own order of operations (removing U or allocations gained nothing). Verdict: not worth it on the CPU without changing numbers.

### Seven points without U or allocations
- Measured (`small`): faer's 7x9 SVD 4.9-6.3 us now, 5.3-6.2 with fixed sizes and its own memory, 5.0-5.6 without U: noise. Results equal, no gain. Verdict: not worth it.

### Convolution of the scales with sums in registers
- Tried: 32 pixels at a time over all weights instead of a row per weight: same bits, 3 times slower (0.72 s against 0.22 s an image). Not worth it; the present loop is good.

### Poses filled in along an image sequence: only the frames that change
- Now: `crates/av-sfm/src/smoothness.rs` (`fill`): 1,000 rounds for each of 24 subsets of the frames, all frames smoothed each time, new lists each time, one thread; the known frames' results are thrown away.
- Proposal (`1-work/src/smooth.rs`): only unknown frames, the turns between frames only where one changed, the subsets of one stride in parallel (they share no frame), end when a round changes nothing.
- Gain: measured, 6 threads: 3,000 frames with a tenth unknown 735 -> 39 ms, with half unknown 674 -> 206 ms. Only sequences with smoothness on.
- Same numbers: all bits equal (made-up path, 3 cases). Effort: small. Verdict: **not worth it** at less than a second, unless the code is touched anyway

## Looked at and rejected
- `av-graph` disjoint sets: path halving over plain lists; the joining is 0.14 of 0.5 s for 14 M matches and its order gives the numbers of the tracks.
- Track building's joining in parallel: other numbers of the tracks.
- Triangulation: keeping the solutions of pairs in short tracks; few repeat.
- `RotationKernel` (`atan2` a point): nothing without passing the limit, and then only for panoramas.
- Cascade hashing: queries and hashing are parallel, only 10 candidates are compared in full. Not run.
- `deduplicate` after the photometric search: serial, estimated 0.3 % of it.
- Colouring landmarks: reading the images is the work, one image per task already.
- Rotation averaging: a full SVD of order 3n, cubic, but panoramas have tens to a few hundred views.
- Colour charts, lens calibration, bootstrap, merging, alignment, statistics: once per scene or already parallel where it counts; read, not timed.
- `av-numeric`: small functions; `Mt19937` and the 3x3 SVD are bound to their order of operations.
- `NonExtremaFiltering` takes 1.2 s a photo at 12 threads against 0.2 s for the default; it is not the default, so not looked into.

## Not exact
- Cholesky's triangular solve on all threads: measured, the bundle adjustment's bits change.
- More than about 3,000 views adjusted at once: the dense reduced system has order 6n (10,000 views: 28.8 GB, and as much again for the copy in column order; the copy alone could go exactly). A sparse factor or conjugate gradients would be needed: other rounding. The local strategy avoids most of it.
- Null spaces of the seven and five point fits by elimination instead of the SVD: several times faster by estimate, other bits.
- Optical flow on the GPU: above.

## Read
Fully or nearly: av-solver but line_search, av-robust, av-graph's sets, av-keyframe; av-matching's kdtree, cascade, tracks, matches, voctree, image_matching, photometric, filtering, geometry, known_poses; av-sfm's bundle, local, expand, filters, score, triangulation, resection, relative_pose, bootstrap, merge, similarity, smoothness, statistics, colorize, transfer; av-multiview's kernels, essential, linear, polynomial, nview; av-features' sift and vlfeat; av-camera's undistort; av-calibration's apply, checkerboard grow, corners, merge, board. Partly: av-sfm's align and panorama, rotation_averaging, distort, colour correction, undistortion; the programs feature_matching, feature_extraction, tracks_building, relative_pose_estimating, sfm_expanding, checkerboard_detection.

## Not covered
- Not opened, or only their list of functions: av-sfm nodal; av-multiview absolute, fundamental, homography, relative; av-camera's intrinsic beyond its types, derivatives and projector; av-calibration's checkerboard nested and draw, lens lines and boards, colour chart search; av-matching's exact, refine, pairs, regions, file; the other programs.
- Nothing was run on x86. Large scenes (1,025 poses, 14 M matches) are Monstree repeated, not real ones. Changes were measured apart, not together in the real programs, so the times of whole programs are estimates.
