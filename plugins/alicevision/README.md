# AliceVision's plugin

The ported programs, one module each in `src/programs`, listed in `programs.list`.

`data/` is what they need, unchanged from `src/aliceVision/image/share/aliceVision/` of [AliceVision](https://github.com/alicevision/AliceVision) (MPL-2.0) at `fd2149bbaadeb8d738c86e239ae63bd4e0b62034`, the commit `baseline/env.sh` pins. `licenses/` has upstream's and that of [rawler](https://github.com/dnglab/dnglab), which reads camera RAW files (the Cargo feature `lgpl`).

`bundle.json` lists what the bundler downloads and adds: the camera database, which has a repository of its own, [sensordb](https://github.com/alicevision/sensordb), from a pinned commit. To update it: the commit, the SHA-256 and the size. The vocabulary tree is not bundled: Meshroom downloads it when a node needs it.
