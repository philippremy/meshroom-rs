# Structure from motion

`av-sfm`, with the solvers of `av-multiview`, the robust estimation of `av-robust` and the optimiser `av-solver`.

## relativePoseEstimating

`av-sfm/src/relative_pose.rs`, with the spherical kernels and solvers in `av-multiview` and the estimation on distances in `av-robust`.

The estimation is random, and which sample wins depends on rounding, so it cannot match upstream pair for pair. `baseline/compare_relative_poses.py` therefore also runs the port on the same tracks with positions changed in the 13th digit. On six Monstree images, over six sets of options, the port differs from upstream in 33 pairs' rotations (by more than 0.0001°), and from itself moved in 27 to 35; the other pairs agree to about 1e-11. Those that differ do so by up to 1.3°. Rotation-only fits agree throughout. Upstream's `sfmBootstrapping` reads the port's file and starts from the same pair.

The models were compared with upstream's two bugs reproduced. Fixed one at a time (see [upstream-quirks.md](upstream-quirks.md)):

- The area fix changes scores by up to 0.05 and nothing else. In the Meshroom case another pair scores best; `sfmBootstrapping` does not read the score, so the start of a photogrammetry reconstruction is not affected.
- The pixel probability fix changes nothing at the default threshold of 4 pixels, and 4 of 14 models with `--distanceThreshold 0`.

On 41 views (298 pairs, 65,600 tracks) it takes 0.4 s and 80 MB, upstream 1.0 s and 404 MB.

## sfmBootstrapping

`sfmBootstrapping`, its `classic` method: the choice of the first pair and its points in `av-sfm`.

Nothing in it is random, and `baseline/compare_bootstrap.py` asks for the same pair and the same scene. Over its cases, and on 41 views, both choose alike, with the same landmarks and observations, and numbers equal to about 1e-14. Upstream's `sfmExpanding` reads the port's `bootstrap.usda` and, on six images, reconstructs the same number of cameras and landmarks as from upstream's. On 41 views it takes 0.1 s and 81 MB, upstream 0.8 s and 405 MB.

The other methods start from depths or a mesh: see [camera-tracking.md](camera-tracking.md).

## Singular values

All SVDs are `av_numeric::svd`, which is `faer`'s: with `nalgebra`'s, three of 2221 points of `sfmBootstrapping` were off by up to 7e-7. Its residuals are about 1e-15.

## Bundle adjustment

`av-solver` repeats what Ceres 2.2 does with the options upstream sets: Levenberg-Marquardt in a trust region, parameters with their own update rule, bounds with a projected line search, the Huber loss, and the points taken out of the linear system first. Of `faer` it uses the dense factorisations, about 30 more crates. `av-sfm/src/bundle.rs` poses a scene to it as upstream's `BundleAdjustmentCeres` does.

`baseline/compare_bundle_adjustment.py` gives both the same scene. On seven of its eight cases, from 2,640 to 188,273 observations, both take the same steps with costs equal to about 1e-10. The eighth starts so far from the solution that upstream does not agree with itself when its points move in their thirteenth digit; the two agree there as far as upstream does with itself. Ceres inverts each point's matrix by cofactors, which the port does too: with a Cholesky factorisation it was steadier on that case than upstream, and over nine starts ended about 12% higher.

On 41 views (188,273 observations), 50 iterations with bounds, the solver's own time and the whole process's memory:

| | Solving, 1 thread | Solving, 12 threads | Peak memory |
| --- | --- | --- | --- |
| Upstream | 22.5 s | 10.7 s | 1.5 to 1.8 GB |
| Port | 9.4 s | 3.5 s | 0.6 GB |

All camera models are handled, each with every distortion. `av-camera/src/projector.rs` has the derivatives of their projections; an `Undistortion` is constant, so it is applied to the observations beforehand, with its inverse derivative as their weight, as upstream does. `baseline/compare_derivatives.py` compares residuals and derivatives with upstream's cost function, for 23 cameras and 499 random points each: they agree to about 1e-12. It compiles upstream's camera classes by themselves and does not need the baseline.

The port gives the same result with any number of threads; upstream does not. Its derivatives are written out and take a seventh of the time of upstream's. Its linear step takes three times as long as upstream's on one thread (6.2 s against 2.1 s).

## sfmExpanding

`sfmExpanding`: resection, triangulation, the outlier filters, the local adjustment strategy and the loop around them in `av-sfm`; the pose from three points and the point from several rays in `av-multiview`.

Random numbers are upstream's and each view and track is seeded as upstream seeds it, so nothing depends on the order or number of threads. Rigs are not ported (see [gaps.md](gaps.md)).

`baseline/compare_expanding.py` runs both with several seeds from the same start. On six views, every seed gives the same poses and the same landmarks and observations to within two. On 41 views, over four seeds:

| | Upstream | Port |
| --- | --- | --- |
| Poses | 41 | 41 |
| Landmarks | 80,997 to 81,013 | 81,007 to 81,011 |
| Observations | 335,509 to 335,577 | 335,533 to 335,567 |
| RMS reprojection error | 1.910 to 1.913 px | 1.909 to 1.913 px |
| Focal length | 3324.37 to 3324.53 px | 3324.35 to 3324.55 px |
| Time, 12 cores | 58 s | 29 s |
| Peak memory | 3.7 to 4.1 GB | 2.6 GB (0.4 GB with `MallocLargeCache=0`: see [gaps.md](gaps.md)) |

Cameras, aligned to upstream's first run, lie within 0.008% of the scene's radius and 0.01°, for the port's seeds as for upstream's.

Most of the port's time, 17 of 27 s, is in resection: about 5,000 poses are tried against all of a view's points, one view at a time until the scene has 30.

## sfmColorizing and sfmTransform

`sfmColorizing` and `sfmTransform`, which follow `sfmExpanding` in Meshroom's photogrammetry. `av-sfm` has the colors (`colorize.rs`), similarities and their robust estimation (`similarity.rs`) and the ways to choose one (`align.rs`). All methods but `from_lineup` are ported (see [gaps.md](gaps.md)).

`baseline/compare_transform.py` runs both on one scene with each method and option. On 6 and on 41 views, the colors are equal and the moved scenes agree to rounding, except where [upstream-quirks.md](upstream-quirks.md) says the port differs on purpose. GPS coordinates are Earth-centred, millions of metres, so their parsing and conversion round as upstream's do; otherwise `auto` differs by 1e-9 of the scene.

On 41 views, the whole process:

| | Time, upstream | port | Peak memory, upstream | port |
| --- | --- | --- | --- | --- |
| `sfmColorizing` | 10 to 15 s | 4 s | 4.7 to 5.0 GB | 1.9 GB |
| `sfmTransform` | 9.5 s | 4 to 5 s | 2.6 to 2.7 GB | 1.1 to 1.2 GB |

## nodalSfM

`nodalSfM` completes Meshroom's two templates for nodal camera tracking. Without translation there is nothing to triangulate, so points are directions, at a distance of 1 from a camera that stays at the origin (`av-sfm/src/nodal.rs`). It starts from the pair with the best score, finds one view after the other from the directions known so far, the one that sees the most first, and adds what each view sees. Then the bundle adjustment refines rotations, camera and directions until no outlier is left. The robust rotation is that of the panoramas, the adjustment that of `sfmExpanding` with the camera's position held.

Two tests in `camera_tracking.rs` film something far away with a camera that turns by 86 degrees, past which a masked ball moves (`cargo test --release -p alicevision --test camera_tracking -- --ignored nodal`, a minute for both). All 24 cameras are within 0.001 degrees of where they were relative to the first, 0.007 through a lens that distorts and is calibrated, and the focal length is right to 0.02 pixels of 875. `nodalSfM` itself takes 1.7 s there, for 41,000 landmarks.

## Objects from two sides

`tracksMerging`, `sfmMerge` and `sfmTriangulating` complete Meshroom's template for an object that is turned over between two sets of photos. Joining tracks is in `av-matching/src/tracks.rs`, scenes in `av-sfm/src/merge.rs`; the similarity between two scenes and the triangulation were there already, for `sfmTransform` and `sfmExpanding`.

`plugins/alicevision/tests/two_sides.rs` photographs a made-up pebble on a table from both sides and computes the template through Meshroom's engine, up to the textured mesh (`cargo test --release -p alicevision --test two_sides -- --ignored`, a minute and a half, needs a GPU). Masks it makes itself stand in for the segmentation, and all images are matched with each other instead of by vocabulary tree. All 46 cameras are within 0.007 of where they were, at a distance of 4.5, and the mesh covers the whole pebble, with every vertex within 0.02 of its surface. Joining tracks passes the cases of upstream's own unit test; the programs were not compared with upstream's by running them.
