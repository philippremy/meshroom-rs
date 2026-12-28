# Data shipped with Meshroom

Copied from [AliceVision](https://github.com/alicevision/AliceVision) (MPL-2.0) at `fd2149bbaadeb8d738c86e239ae63bd4e0b62034`, the commit `baseline/env.sh` pins:

| Here | Upstream |
| --- | --- |
| `config.ocio`, `luts/` | `src/aliceVision/image/share/aliceVision/` |
| `templates/` | `meshroom/*.mgt` |
| `licenses/` | `COPYING.md`, `LICENSE-MPL2.md`, `LICENSE-MIT-libmv.md` |

`licenses/LICENSE-LGPL-2.1-rawler.txt` is that of [rawler](https://github.com/dnglab/dnglab), which reads camera RAW files and is linked into Meshroom and all plugins (the Cargo feature `lgpl`). The segmentation and preview plugins have their own copies.

Unchanged but for the object templates (`photogrammetryObject*.mgt`), whose segmentation asked for `main`, which finds nothing: their `prompt` is empty, and the turntable's `FeatureExtraction` has the `maskExtension` of its masks, `exr`. The one for two sides had 120 of its author's photos in the second `CameraInit`; they are removed. See `docs/upstream-quirks.md`.

Update the templates together with the node descriptions in `crates/meshroom-core/nodes`: they hold node versions, which have to match.

The camera database has a repository of its own, [sensordb](https://github.com/alicevision/sensordb): the bundler downloads it from a pinned commit and checks its SHA-256 (`../src/main.rs`). The vocabulary tree is not bundled: Meshroom downloads it when a node needs it.
