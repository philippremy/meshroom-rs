# Camera tracking

`keyframeSelection`, `applyCalibration`, `sfmTransfer`, `sfmTriangulation`, `convertDistortion`, `exportDistortion` and `meshDecimate` make up Meshroom's template for camera tracking without a calibration, with `sfmExpanding --useTemporalConstraint` and the plugin for [previews](plugins.md#scene-preview). `checkerboardDetection` and `distortionCalibration`, ported from the release 3.4.0, those of the one with a calibration.

## Videos

- `av-video` reads videos. `Video` knows the time of every frame, which AVFoundation lists without decoding, so frames are found by their number even if they are not evenly spaced. Each thread decodes a part of its own with `Frames`. The frames come upright and with the colors of ordinary images; those of HDR and wide-gamut videos are converted, on macOS by the system.
- On Windows, `av-video` loads Media Foundation at run time, as the N editions lack it. It asks for the decoder's own pixels (NV12 or P010) and makes the image itself (`yuv.rs`), so that the result does not depend on Windows' video processing. How HDR is made darker was measured on macOS. The turn, colors, camera and lens come from the file's header (`quicktime.rs`).
- On Linux, `av-video` has GStreamer list the times of the stored samples, then decode (`gstreamer.rs`), in software where possible, so that all computers give the same. The image is made as on Windows. Some files do not store the times of all frames, such as AVI with frames out of order; there the decoded frames are counted, always from the first one. On Windows, GStreamer reads what Media Foundation cannot, if Meshroom downloaded it (`fallback.rs`): `ALICEVISION_GSTREAMER` names its folder, and `ALICEVISION_VIDEO_DECODER=gstreamer` leaves Media Foundation out. Waiting for GStreamer ends with an error after a minute without progress. The test `frames_are_those_of_macos` compares it with AVFoundation on a Mac that has GStreamer's official package; it is ignored by default.

## Keyframes and calibration

- `av-keyframe` has the choice of keyframes (`selection.rs`) and the optical flow they are chosen by (`flow.rs`). Given the same shrunk images, the scores equal OpenCV's in all six digits that are written.
- `av-sfm/src/smoothness.rs` smooths the camera's path: a cost on the differences of consecutive poses in the bundle adjustment, and poses for frames that have none.
- `av-calibration/src/checkerboard` finds checkerboards: corners at several sizes of the image, boards grown from them, then boards merged and nested ones joined. `av-calibration/src/lens` finds a lens's distortion from them: first what makes the boards' lines straight, in steps that free more and more parameters, then, for anamorphic lenses, the squeeze that makes them views of a flat board, with errors measured before the squeeze, or a small one would fit anything. The derivatives by the models' parameters are in `av-camera/src/undistort_parameters.rs`.
- `av-calibration` also gives a scene a calibration made beforehand (`apply.rs`) and converts distortions (`undistortion.rs`). Simplifying meshes is in `av-mesh/src/decimate.rs`.

## The test

`plugins/alicevision/tests/camera_tracking.rs` films a made-up wall, in front of which a masked ball moves, and computes the template through Meshroom's engine (`cargo test --release -p alicevision --test camera_tracking -- --ignored`, four and a half minutes, needs a GPU). All 48 cameras are within 0.0023 of where they were, at a distance of 4, and the middle of the simplified mesh within 0.04 of the wall. A second test films it through a lens that distorts and gives the template with a calibration four pictures of a checkerboard (six minutes): the lens is found to 0.03 pixels, the cameras to 0.0025. A third computes only the template `distortionCalibration`, in seconds. Masks it makes itself stand in for the segmentation, and images are matched without the vocabulary tree.

## Depths

`depthmapTracksInjecting`, `sfmBootstrapping --method depth` and the depths in `sfmExpanding` are for Meshroom's template for camera tracking with depth. They help where a camera hardly moves, so that nothing can be triangulated.

- **The start** (`av-sfm/src/bootstrap.rs`): the points one image has at its depths are looked for in the images it is paired with, each of which gets its pose from them. The image whose points fit the others best is taken, with the one that fits it best.
- **Growing** (`triangulation.rs`): a track that cannot be triangulated gets its point from one of its depths, that which most of its images agree with. `--ignoreMultiviewOnPrior` does so for all tracks. The bundle adjustment holds the points near their depths (`bundle.rs`), so the scene is in the depths' units, usually meters.

Tried on a film with the depths of `DepthAnything3`, 8 frames at a time, against the cameras found from all 112: where the camera moved by 0.1 and 0.4 % of the distance to the scene, `--method classic` found no pair to start from, and with depths all 8 frames got a camera, though with movements that small the path is only roughly right: its cameras are typically 7 to 26 % of the path's own extent off. At 9.5 % both ways work and are 1 to 2 % off. On two sets of ordinary photos the cameras with and without depths are 0.1 to 0.3 % of the scene's extent apart.

A test in `camera_tracking.rs` computes the template on the film of the wall, if the plugin and its model are there (`the_template_with_depths_follows_the_camera`, five minutes). All 48 cameras are within 0.011 of where they were, at a distance of 4. Without depths it is 0.0023: where the camera moves enough, depths estimated by a network make the result a little worse.

## A scan of the place

`sfmPoseInjecting`, `sfmSurveyInjecting`, `sfmSplitReconstructed`, `maskProcessing`, `maskEroding`, `sfmBootstrapping --method mesh` and `mesh_single`, and `sfmExpanding --meshFilename` are for Meshroom's template for camera tracking with LiDAR, together with the segmentation plugin's `VideoSegmentationSam3` ([plugins.md](plugins.md)). One frame's pose in the scan is given; the others follow from it, in the scan's place and size.

- **Points on the mesh** (`av-sfm/src/triangulation.rs`): a track that cannot be triangulated gets its point where the ray of one of its views meets the mesh (`av_mesh::RayMesh`), that which most of its images agree with. `--ignoreMultiviewOnPrior` does so for all tracks. In the bundle adjustment (`bundle.rs`) such a point is a direction from that view, so it stays on the mesh while the view moves.
- **Survey points**, known places marked in images, are held by residuals of their own.

`plugins/alicevision/tests/lidar_tracking.rs` films a made-up wall and computes the template through Meshroom's engine, with the wall as the scan and the pose of one frame (`cargo test --release -p alicevision --test lidar_tracking -- --ignored`, two and a half minutes). All 24 cameras are within 0.0008 of where they were, at a distance of 4, and within 0.021 after the template's last step, which smooths the path.

Tried on an iPhone 12 Pro's recording: 200 frames of a room, every fifth used, against a mesh of the depths of the same frames, and compared with the phone's own positions. These are not exact either: its depths agree to 2 cm over such a stretch. Where the camera moved by 0.5 m, with the known pose and the lens held (`sfmPoseInjecting --lockPoses`, `sfmExpanding --lockAllIntrinsics`) all 40 cameras are found, typically 1.9 cm off and at most 4.5. With both free, as in the template, it is 15 cm: so short a path says too little about the lens. In another stretch only 5 of 40 cameras were found with the phone's focal length held, as the distortion was held at zero with it; with the lens free all were, typically 5.5 cm off. So lock the pose, and calibrate the lens before if the camera moves little.

A camera that only turns is in [sfm.md](sfm.md#nodalsfm).
