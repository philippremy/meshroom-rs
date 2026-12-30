# Meshes

## meshing

`aliceVision_meshing` (`programs/meshing.rs`, `av-fusecut`, with `clean` of `av-mesh`) ports `Fuser`, `PointCloud`, `DelaunayGraphCut` and `MeshClean`: the bounding box comes from the SfM landmarks (`space.rs`) or `--boundingBox`; the depth maps' pixels are fused into a point cloud with their views (`point_cloud.rs`); a Delaunay triangulation of it (`axiolid-tetrahedralize`, wrapped in `tetra.rs` with the infinite cells emulated) gets a weight per cell and facet by marching rays from each point to its views (`graph_cut.rs`, `march.rs`); a Boykov-Kolmogorov max-flow (`av-graph/src/max_flow.rs`) labels cells full or empty; the surface between them is cleaned of bubbles, small groups, bad solid angles and large helper-point triangles (`mesher.rs`) and of non-manifold vertices (`clean.rs`). The kd-tree is `kiddo`. Float sums over cells are atomic (a compare-and-swap on the bits), so there is no `unsafe`.

- With `--seed 1` the port's runs equal each other bit for bit; upstream's differ from each other (`upstream-quirks.md`).
- On Monstree's six views (upstream's filtered depth maps, `--seed 1`): 41 463 points after the pixel size filter (upstream's three runs: 40 790 to 41 013), 37 418 to 37 629 mesh vertices (upstream 37 077 to 37 303), 74.7k to 75.1k triangles (74.0k to 74.4k), area 6.04 to 6.15 (6.03 to 6.10), the same bounding box. Vertices lie 2.4 mm from upstream's in the median (0.7 mm between two runs of upstream), 4.9 mm at 90 %.
- It takes 1.7 to 2.6 s with 172 MB resident, against upstream's 5.1 s and 1.30 GB. The memory is mostly upstream's full-size arrays of points and kd-tree entries over every pixel; the port keeps the valid points of each view.
- `python3 -I baseline/compare_meshing.py <A.obj> <B.obj>` compares two meshes: counts, area, bounding box and nearest-vertex distances.

## meshFiltering

`aliceVision_meshFiltering` (`programs/mesh_filtering.rs`, `av-mesh/src/filtering.rs`) is AliceVision's own code (`Mesh`, `MeshClean`, `MeshAnalyze`, `MeshEnergyOpt`), not the vendored MeshSDFilter, which only `meshDenoising` uses. The OBJ is read as Assimp reads it: its own float parser (integer and fraction rounded to single precision one after the other), points joined where equal and numbered by first use, triangles with a point twice dropped. Then the triangles the filters choose are removed, the points that make the surface a non-manifold are split (`Cleaner`, as meshing does), and the surface is smoothed by Laplacian steps (each point moves by `lambda` times the bi-Laplacian step, within the box of the original points). On Monstree's meshing output (37 020 points, 73 992 triangles) the default run gives the same triangles as upstream's and the points the same but for 44 that differ by one step of single precision; subsets, ratio and large-triangle filters give the same triangles. It takes 0.1 s and 40 MB against upstream's 0.35 s and 118 MB. `python3 -I baseline/compare_mesh_filtering.py <upstream .obj> <port .obj>` compares two outputs. `Mesh::write_obj` numbers points by first use, as Assimp's exporter does.

## texturing

`aliceVision_texturing` is the last step of Meshroom's photogrammetry graph. Input: the dense point cloud scene (landmarks with observations), the filtered mesh, and the folder of `exportImages` EXRs (their `AliceVision:EVComp` is read for `--correctEV`). Output: `texturedMesh.obj` + `.mtl` and one texture per atlas (UDIM names `texture_1001.exr`, ...).

What is missing, normal, height and displacement maps among it, is in [gaps.md](gaps.md).

Its steps, each checked against upstream on Monstree's six views:

1. **Textured mesh** (`av-mesh/src/textured.rs`): UV coordinates, triangle UV ids and material ids; the writer makes OBJ + MTL as Assimp's exporter does.
2. **Visibility**: reference points and their views from the dense scene; pull from the nearest reference point (kiddo); push to the nearest triangle (own BVH, tested against brute force); the union as PullPush.
3. **Subdivision** towards `--subdivisionTargetRatio` (default 0.8) of the reference density, by edge midpoints, with the four nearest reference points as the local edge length.
4. **Basic unwrap** (`UVAtlas`): one chart per triangle, merged along edges with a camera in common, packed by rectangle into atlases. Deterministic, so the UV coordinates equal upstream's.
5. **Texture generation**: per triangle the best cameras by projected area and vertex support, assigned to frequency bands; per camera a Laplacian pyramid (Gaussian downscale by `--multiBandDownscale`, via `av_image::resize::Taps` with a Gaussian kernel, OpenImageIO's arithmetic); rasterised into per-band accumulators. Upstream's loop over triangles writes shared border texels from several threads; the port splits the texture into bands of rows so no two threads write the same texel, and processes atlases in chunks as memory allows (an 8192-pixel atlas with 4 bands is 4 GB of accumulators).
6. **Output**: edge padding or hole filling, optional downscale, working to output colour space (OCIO), EXR (half) / PNG / JPEG / TIFF through the existing writers.
7. **Program**: the options of upstream's `main_texturing.cpp`, Meshroom's node names.

LSCM and ABF unwrapping come from Geogram upstream. The port uses `uvunwrap`, whose UVs are others, but valid; on Monstree's mesh it was faster than `foil`, with a fuller atlas and less stretch. It does both LSCM and ABF; `av-mesh/src/unwrap.rs` converts its pages to atlases and flips v to the OBJ convention.

On Monstree's six views with Pull remapping the port's meshes have the same triangles as upstream's and the same texture coordinates (but for six triangles); the textures differ by less than 1e-3 on all but 0.04 % of the values. The default PullPush run takes 13 s against upstream's 26 s. `--fillHoles` is OpenImageIO's push-pull (`av_image::fill_holes`, triangle filter, in `av_image::resize_with`); textures are written as exr, png or jpg.

## Laser scans

For Meshroom's template `lidarMeshing`, `importE57` reads the scans (`av-ingest/src/scans.rs`), thins them out and divides the space into regions of at most `--maxPointsPerBlock` points (`av-fusecut/src/scans.rs`); `lidarMeshing` makes a mesh of each region as `meshing` does from landmarks, with the scanner's places as cameras; `lidarDecimating` leaves out points as long as the surface stays within `--errorLimit`; `lidarMerging` puts the regions together. The regions are listed in a JSON file, which is upstream's.

`cargo test --release -p alicevision --test laser_scans` scans a made-up room from two places: each wall of the mesh has 97 to 103 % of its area. With `-- --ignored` it runs the template through Meshroom's engine. Two scans of [libE57's examples](http://www.libe57.org/data.html), at 1 cm: `pump` (5 places, 1.2 million valid points) takes 7 s, `manitou` (5 places, 1.1 million) 32 s. `Trimble_StSulpice-Cloud-50mm` (5 places, 8.5 million, no rows and columns), at 5 cm in 25 regions, takes 4 minutes, 9 s of them for the import.

`cargo run --release -p alicevision --example phone_scan -- <recording> <output.e57>` turns a recording of the iPhone app Stray Scanner into scans, one for every 15th frame, whose intensity is the confidence (`--minIntensity 0.9` takes only the best). The mesh of a living room recorded for 96 s is recognisable but rough: the phone's own positions drift, and depths measured more than 600 frames apart differ by 6 cm in the middle case.
