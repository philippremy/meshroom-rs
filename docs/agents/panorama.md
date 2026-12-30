# Panoramas

The eight programs of Meshroom's panorama templates. `av-panorama` has what is about images: the fisheye circle, Papywizard's files, warping, seams, blending, assembling and finishing. The rotations are in `av-multiview/src/rotation_averaging.rs`, `av-sfm/src/panorama.rs` and, as 2D constraints, in the bundle adjustment.

Images stay on disk and are read when a part needs them; merging and post-processing read and write a few rows at a time (`av-image/src/strips.rs`), as a panorama can be larger than the memory.

`plugins/alicevision/tests/panorama.rs` photographs a made-up world and computes both templates through Meshroom's engine (`cargo test --release -p alicevision --test panorama -- --ignored`, about two minutes). With 48 photos of 1200×800, the 16 cameras are within 0.002° of the true ones and 99.7 % of the panorama within 5 % of the world's brightness; with 18 fisheye photos the 6 cameras are within 0.005°.

`baseline/compare_panorama.py` compares the filling around images, the distances, the first labels, the graph cut and the whole of upstream's `processImage` for its three ways of blending, on three scenes: every number is the same. `baseline/compare_rotation_averaging.py` compares `L2_minimization`: the same to 5e-8 radians when both go on until nothing moves. For what is not compared, see [gaps.md](gaps.md).
