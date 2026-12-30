# Dependencies

Each is decided individually. C and C++ libraries are avoided where possible, even if results then differ.

## In use

| Upstream | Choice |
| --- | --- |
| VLFeat SIFT | ported to Rust (`av-features`), with bit-exact results; AliceVision's code around it only has to give the same results |
| Eigen | `nalgebra` |
| Eigen's `JacobiSVD` | `faer`'s, through `av_numeric::svd`. `nalgebra`'s SVD is wrong in the sixth digit or later for a few matrices in ten thousand |
| Boost.ProgramOptions | `clap`. Compatible with upstream's syntax, with improvements such as better help. |
| USD | `openusd` (pure Rust); upstream reads what it writes, and the reverse |
| libE57Format | `e57`, pure Rust, with its feature `crc32c` for the processor's checksum instructions |
| OpenMesh, for simplifying meshes | `meshopt-pure`, meshoptimizer in Rust; the triangles differ from OpenMesh's |
| OpenCV's `VideoCapture`, that is FFmpeg | the system's decoder (`av-video`): AVFoundation on macOS through `objc2-av-foundation`, `objc2-core-media` and `objc2-core-video`. Media Foundation on Windows through `windows`. GStreamer on Linux, from the distribution, with declarations of our own for the functions needed. Both are loaded when a video is opened, through `libloading` |
| OpenImageIO's reader of HEIC (libheif) | the system's decoder (`av-image/src/heif.rs`): ImageIO on macOS through `objc2-image-io` and `objc2-core-graphics`, the Imaging Component on Windows through `windows`, libheif on Linux, loaded when needed (`libloading`). HEVC is patented, so we ship no decoder |
| OpenImageIO's and OpenCV's image filters, for `imageProcessing` | our own (`av-image/src/filters.rs`), with the same results: `baseline/compare_filters.py` |
| OpenCV's DeepFlow | our own (`av-keyframe/src/flow.rs`), with the same scores for keyframes |
| Assimp, for PLY point clouds | `ply-rs-bw` |
| Assimp, for mesh files | `stl_io` (read STL), `gltf` and `gltf-json` (read and write glTF and GLB), `fbxcel` (write FBX) and `fbxcel-dom` (read FBX); PLY by `ply-rs-bw` to read and by hand to write; STL is written by hand (`stl_io` wants the whole list at once) |
| OpenImageIO, for image sizes | `imagesize`, the same as upstream on JPEG, PNG and TIFF |
| OpenImageIO, for pixels | `image` (JPEG, PNG, TIFF, WebP; pure Rust), bit-exact with the baseline on photos: `baseline/compare_decode.py`, to be rerun after upgrading it. EXR through `exr`. |
| OpenColorIO | `ocio`, pinned: a young Rust port, matching the baseline to the last bit for sRGB and linear. `opencolorio-rs` does not build on macOS. |
| OpenImageIO, for metadata | `kamadak-exif` for EXIF, `exr` for EXR headers; the JFIF and PNG resolution fields are read by hand |
| LibRaw | `rawler` (LGPL-2.1), behind the feature `lgpl`, which is on by default: see [images.md](images.md#camera-raw) |
| Boost.PropertyTree, for Papywizard's XML files | `roxmltree` |
| `std::hash`, for IDs | `xxhash-rust` (XXH64) |
| Boost.Log | `tracing` with `tracing-subscriber` |
| Boost.JSON, PropertyTree | `serde_json` |
| `std::regex` | `regex` |
| Exceptions | `thiserror` in the libraries, `anyhow` in the programs |
| TBB, OpenMP | `rayon` |
| Ceres, for bundle adjustment | our own Levenberg-Marquardt on `faer`'s dense factorisations (`av-solver`): see [sfm.md](sfm.md#bundle-adjustment) |
| FLANN | our own randomised k-d forest, built the same way as FLANN's; matches differ, recall is about the same |
| SIMD | `std::arch`, picked at run time: dot products on arm64, AVX2 on x86_64; the rest is left to the compiler, for [x86-64-v3](programs.md#x86-64-v3) |
| LEMON, for tracks | our own union-find (`av-graph`): the numbering of tracks comes from how LEMON's lists them, which no crate reproduces |
| `system::MemoryInfo` | `sysinfo` |
| Boost.Geometry, for the area of a convex hull | our own, some twenty lines (`av-numeric`) |
| Boost.JSON, for tracks files | `serde` derive over `serde_json`: they are large, and it needs no tree of generic values |
| Geogram, for tetrahedra | `axiolid-tetrahedralize`, wrapped in `av-fusecut/src/tetra.rs`. Another tetrahedralisation gives another mesh, as good as upstream's |
| Geogram, for unwrapping | `uvunwrap`: least-squares conformal maps, both for LSCM and ABF |
| nanoflann | `kiddo` |
| Embree | our own tree of triangles (`av-mesh/src/bvh.rs`) |
| Boost.Graph and the max-flow of Boykov and Kolmogorov | our own (`av-graph`) |
| Alembic | `av-alembic`, pure Rust: an Ogawa reader and writer, with the Xform, Camera and Points schemas AliceVision uses. No HDF5. `av-sfmdata` builds the `mvg*` scene layout on top of it. |

## Not decided

For what is not ported yet.

| Upstream | Options | Concern |
| --- | --- | --- |
| Clp and Osi | `highs`, `clarabel`, `good_lp` | Another solver can return another optimum |
| CCTag | a C++ shim | No crate |
| MeshSDFilter | port the parts that are used | No crate |
| Expat, for lens profiles | `roxmltree`, which is there already, or `quick-xml` | |

Anything that needs a C or C++ library goes behind a feature or into its own `-sys` crate, so that the rest builds without a C++ toolchain.
