# Features, matches and tracks

## featureExtraction

`featureExtraction`, in `av-features` (describers, `.feat` and `.desc` files), `av-ingest` (masks, fisheye circles, scheduling) and the program.

It differs from upstream in how it works, besides the fixes:

- **Equal ranks** keep their order, where upstream's sorting is arbitrary. Files list such features in another order, and at a limit another orientation of a point may be kept.
- **Memory and threads.** As many images are processed at once as fit in half of the installed memory, or in `--maxMemoryAvailable`; upstream asks what is free, which on macOS is very little. `--parallelImages` sets the number instead. The work within an image is also shared between threads, and the results do not depend on how many there are. The large buffers are reused from one image to the next: macOS's allocator does not reuse freed blocks of that size well, and memory grew with every image.

`baseline/compare_features.py` compares it with upstream. Features are matched by their `.feat` line and descriptor, since the order within equal ranks differs (upstream's comes from libc++'s `std::sort`, so a Linux build would differ too). Matched features are the same byte for byte. Per case, up to 8 are not matched: another orientation of a point kept at a limit, and keypoints on the last row. `AdaptiveToMedianVariance` matches in the same way.

## imageMatching

`imageMatching`, in `av-matching` (selecting pairs, the pair file) and the program. The frustum method is not ported (see [gaps.md](gaps.md)).

`baseline/compare_image_matching.py` compares it with upstream on the same scenes: apart from the fixes, the pair files are identical, and combined scenes hold the same values.

### The vocabulary tree

`av-matching/src/voctree.rs`: reading a trained tree, giving each descriptor its word, and finding the images that share most. Upstream's `createVoctree` and the other tools of the tree are not ported.

On 41 views, the number of words every pair of images shares is upstream's, with 500 descriptors per image and with all (`compare_image_matching.py`, which asks upstream's `voctreeQueryUtility`). The pairs themselves differ from upstream's where its bugs did (see [upstream-quirks.md](upstream-quirks.md)). The whole process, with the tree of 512,000 words:

| Descriptors per image | Time, upstream | port | Peak memory, upstream | port |
| --- | --- | --- | --- | --- |
| 500 (Meshroom's) | 0.41 s | 0.08 s | 350 MB | 290 MB |
| All | 2.2 s | 0.5 s | 440 MB | 390 MB |

The tree is read with plain file reads and its centres are laid out eight side by side, which the compiler turns into SIMD without changing a result. Images are compared through a list per word, so that only images that share a word cost anything.

## featureMatching

`featureMatching`: the search and the geometric filtering in `av-matching`, solvers and kernels in `av-multiview`, AC-RANSAC and LO-RANSAC in `av-robust`, libc++'s random numbers in `av-numeric`, undistortion in `av-camera`.

- **Search.** `BRUTE_FORCE_L2` is exact and compares four queries with four descriptors at a time; upstream adds up distances in single precision, about ten times slower. `ANN_L2` builds four randomised k-d trees for each image, seeded by the view, and compares 128 descriptors per query, as upstream sets FLANN up. Both cascade hashing methods are upstream's.
- **Homography growing** refines each homography with `av-solver`, as upstream does with Ceres.
- **Repeatable.** The results do not depend on the number of threads, nor on how the pairs are split into chunks, except for `FAST_CASCADE_HASHING_L2` (see [upstream-quirks.md](upstream-quirks.md)). Each pair's geometry is seeded as upstream seeds it.
- **Numbers.** The random numbers are upstream's, so both sample the same points from the same matches. The results still part: the errors of the sampled points are rounding noise, their order decides which points later samples take, and a change in the 13th digit of the input moves the port's own inliers by as much as they differ from upstream's.

`baseline/compare_matching.py` compares it with upstream, option by option, and runs the geometric filtering on upstream's own putative matches through the `filter_matches` example. On the six Monstree images:

| Stage | Agreement |
| --- | --- |
| Exact search | the same search, but the duplicate filters keep different matches: 95% shared |
| `ANN_L2` | finds 92% of the port's exact matches; upstream's finds 93% of upstream's |
| Cascade hashing | likewise 69%; upstream 68% |
| Fundamental and homography filters, same input | 97 to 99% of the matches shared |
| Homography growing, upstream's putative matches | the same matches |

On 149 pairs of `dspsift` features (20,000 per image, Apple M4 Pro), a run with an approximate method takes about half of upstream's time, with about the same memory or less; the exact search takes 8 s, upstream's 93 s.

Upstream's `incrementalSfM` reads the port's match files, in one file or one for each view, and places all six cameras. Its landmarks:

| Matches from | `ANN_L2` | Exact search |
| --- | --- | --- |
| upstream | 8435 | 8483 |
| the port | 8451 | 8532 |

The duplicate filter matters here. Dropping only matches identical in both points leaves one point matched to two places, and loses 2% of the landmarks to contradictory tracks.

## tracksBuilding

`tracksBuilding`: tracks and the reading of match files in `av-matching`.

Later programs refer to tracks by number, so the tracks are numbered as upstream numbers them. A track with two features of one view keeps another than upstream's (see "Track forks").

`baseline/compare_tracks.py` compares it with upstream on the same matches: every track has the same number, features, positions and scales, but for that choice at forks, and upstream's `relativePoseEstimating` reads the port's file as its own. On 41 views with 142,000 matches (65,600 tracks) it takes 0.65 s and 48 MB, upstream 1.2 s and 262 MB.

### Track forks

41 Monstree views, upstream's features and matches, the port from `tracksBuilding` to `sfmExpanding`. 2.7% of tracks have two features of one view, but they are long ones, with 8% of all observations. Judged against cameras built without any forked track:

| Feature at a fork | Within 4 (error / scale) | Within 1 |
| --- | --- | --- |
| Joined last (upstream) | 97.7% | 77.6% |
| Most matches (the port) | 99.4% | 87.5% |
| Better of the candidates | 100% | 92.5% |
| For comparison, views of tracks without forks | 99.7% | 90.3% |

Ties in match count (a fifth of forks) are best broken by the lowest feature number.

| Tracks | Landmarks | Observations | RMS px | Cameras from two halves of the tracks: position, degrees |
| --- | --- | --- | --- | --- |
| Joined last (upstream) | 81,009 | 335,548 | 1.91 | 0.027%, 0.033 |
| Most matches | 81,010 | 335,700 | 1.90 | 0.023%, 0.029 |
| View dropped from the track | 80,993 | 332,350 | 1.89 | 0.022%, 0.026 |
| Track dropped (the program's default) | 78,610 | 308,330 | 1.84 | 0.024%, 0.026 |

The port keeps the feature with the most matches. It leaves no view out, and lands almost as close as features of tracks without forks. The cameras of all four lie within 0.011% of the scene's radius and 0.012° of those of the joined-last rule. The last column is a mean of three splits and noisy. The lower RMS of the last two rows comes partly from having fewer observations.
