# Scenes and cameraInit

## convertSfMFormat

- **Formats:** `.sfm` and `.json`, including older format versions, `.usda`, `.usdc` and `.usd` (Meshroom's default output is `.usda`, with the landmarks in a `.usdc` layer next to it), `.ply` and `.baf`, and reading ground truth datasets.
- **Also:** `.abc` (Alembic, through `av-alembic`).

`baseline/compare_convert.py` compares it with upstream: apart from the fixes in [upstream-quirks.md](upstream-quirks.md), the numbers are identical, except what upstream recomputes from a pose (within 1e-12).

`baseline/reference.sh` produces examples of the formats.

USD files hold a prim for each 2D constraint, tens of thousands in a panorama. `openusd` looks through all children of the parent for each new one, which took 170 s for 67,000; `av-sfmdata/src/usd/write.rs` authors each in a layer of its own and tells the parent once, in 2.5 s, with the same file as the result.

## cameraInit

`cameraInit`, in `av-image` (metadata, sensor database), `av-ingest` and the program.

View and intrinsic IDs differ from upstream's (see [comparing.md](comparing.md)). A view ID still depends on what upstream's depends on: file type and name, serial numbers, date, image size, and the folder or the file's modification time when the metadata says too little.

`baseline/compare_camera_init.py` compares it with upstream: apart from the fixes, views, metadata and intrinsics are the same. The sensor database is upstream's `cameraSensors.db`, which the baseline downloads; the port does not ship it.
