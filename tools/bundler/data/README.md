# Data shipped with Meshroom

Copied from [AliceVision](https://github.com/alicevision/AliceVision) (MPL-2.0) at `fd2149bbaadeb8d738c86e239ae63bd4e0b62034`, the commit `baseline/env.sh` pins:

| Here | Upstream |
| --- | --- |
| `templates/` | `meshroom/*.mgt` |

`COPYING.md`, `standard-licenses/` and `templates/photogrammetryPlainSurfaces.mgt` (`photogrammetry.mgt` with the depth plugins) are ours: see `src/licenses.rs`.

Unchanged but for `cameraTracking.mgt` and the object templates (`photogrammetryObject*.mgt`), whose segmentation asked for `main`, which finds nothing: their `prompt` is empty, and the turntable's `FeatureExtraction` has the `maskExtension` of its masks, `exr`. The one for two sides had 120 of its author's photos in the second `CameraInit`; they are removed. In `cameraTracking.mgt`, `SfMTriangulation` took the input of `SfMTransfer`, which has no poses, instead of its output. In `cameraTrackingDepth.mgt`, our `DepthAnything3` takes the place of `MoGe`, which there is no plugin for. See `docs/agents/upstream-quirks.md`.

The templates `cameraTracking`, `cameraTrackingDepth`, `cameraTrackingLidarWithMeshResection`, `distortionCalibration`, `nodalCameraTracking` and `photogrammetryAndCameraTracking` are those of the release 3.4.0, as are the nodes `CheckerboardDetection`, `DistortionCalibration` and `PrepareDenseScene`: they are newer than the commit's.

Update the templates together with the node descriptions in `crates/meshroom-core/nodes`: they hold node versions, which have to match.

AliceVision's own data is in its plugin, `plugins/alicevision`.
