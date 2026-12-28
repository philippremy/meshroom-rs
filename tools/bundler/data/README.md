# Data shipped with Meshroom

Copied from [AliceVision](https://github.com/alicevision/AliceVision) (MPL-2.0) at `fd2149bbaadeb8d738c86e239ae63bd4e0b62034`, the commit `baseline/env.sh` pins:

| Here | Upstream |
| --- | --- |
| `templates/` | `meshroom/*.mgt` |
| `licenses/` | `COPYING.md`, `LICENSE-MPL2.md`, `LICENSE-MIT-libmv.md` |

`licenses/LICENSE-LGPL-2.1-rawler.txt` is that of [rawler](https://github.com/dnglab/dnglab), which reads camera RAW files and is linked into Meshroom and all plugins (the Cargo feature `lgpl`). The plugins have their own copies.

Unchanged but for `cameraTracking.mgt` and the object templates (`photogrammetryObject*.mgt`), whose segmentation asked for `main`, which finds nothing: their `prompt` is empty, and the turntable's `FeatureExtraction` has the `maskExtension` of its masks, `exr`. The one for two sides had 120 of its author's photos in the second `CameraInit`; they are removed. In `cameraTracking.mgt`, `SfMTriangulation` took the input of `SfMTransfer`, which has no poses, instead of its output. See `docs/upstream-quirks.md`.

The templates `cameraTracking`, `cameraTrackingDepth`, `cameraTrackingLidarWithMeshResection`, `distortionCalibration`, `nodalCameraTracking` and `photogrammetryAndCameraTracking` are those of the release 3.4.0, as are the nodes `CheckerboardDetection`, `DistortionCalibration` and `PrepareDenseScene`: they are newer than the commit's.

Update the templates together with the node descriptions in `crates/meshroom-core/nodes`: they hold node versions, which have to match.

AliceVision's own data is in its plugin, `plugins/alicevision`.
