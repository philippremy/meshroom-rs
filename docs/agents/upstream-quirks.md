# Upstream bugs and quirks

Behaviour of upstream AliceVision that can give surprising results. **Kept** means the port does the same; **fixed** means it differs from upstream on purpose. Bugs in parts not ported yet are listed last. What the port cannot do yet is in [gaps.md](gaps.md).

## Kept

### featureExtraction

| What happens | Cause | Where |
| --- | --- | --- |
| `dspsift` with `GridSort` (Meshroom's default) keeps only one kind of blob, bright or dark, wherever a grid cell is crowded. On three Monstree photos, about half of the 76,000 to 80,000 detections were of each kind, and all 20,000 kept were of one. `GridSortScaleSteps` and `GridSortOctaveSteps` rank the same way within a scale step | Features are ranked by the signed peak of the difference of Gaussians. `sift` ranks by its absolute value | `av-features/src/sift/dsp.rs` |
| `dspsift` with `Static` (the command line's default) ignores `--gridFiltering` and keeps the largest features, however they are spread | The grid filter is skipped for `Static` | `av-features/src/sift/dsp.rs` |
| `dspsift` with `GridSortOctaves` ranks by scale alone | No case for it in the sorting | `av-features/src/sift/dsp.rs` |
| Each grid cell keeps one feature fewer than its share before the rest is filled up; the effect is very small | Off by one in the count | `av-features/src/sift/filter.rs` |
| Running again with other options into the same folder changes nothing | A view whose `.feat` and `.desc` exist is skipped | `av-ingest/src/features.rs` |
| Mask pixels with gray values 1 to 6 (of 255) count as black | Masks are converted from sRGB to linear, then rounded to 8 bits | `av-image/src/pixels.rs` |
| A DSP-SIFT patch that reaches past the right image border repeats the last column but one | Off by one in VLFeat | `av-features/src/vlfeat/covdet.rs` (`pad`) |

### imageMatching

| What happens | Cause | Where |
| --- | --- | --- |
| `Sequential` pairs images that are far apart in time if their names do not sort by number (`img10` comes before `img2`) | Views are sorted by image path as text; frame numbers are not used | `av-matching/src/image_matching.rs` |
| With two scenes, `Sequential` only pairs images of A with each other, whatever `--matchingMode` says | B is not used | `plugins/alicevision` |
| With `--removeDuplicates false`, images are paired with themselves, and pairs appear in both orders | A view in both scenes counts for each | `av-matching/src/image_matching.rs` |
| `--outputCombinedSfM` has no landmarks, even if a scene had them | Only views, intrinsics, poses and surveys are read | `plugins/alicevision` |
| `--weights` changes nothing, and nor do the weights computed without it | Pairs are scored by the number of words seen exactly once in both images, which no weight enters. A word seen twice in an image counts for nothing | `av-matching/src/voctree.rs` |
| Images are paired up to `--nbMatches` however little they share | No score is too low. Of 41 Monstree images, about half of all pairs share no more than 1 word of 500 | `av-matching/src/voctree.rs` |

### featureMatching

| What happens | Cause | Where |
| --- | --- | --- |
| `FAST_CASCADE_HASHING_L2` gives other matches when the pairs are split into other chunks | It subtracts the mean of the views it has loaded | `av-matching/src/photometric.rs` |
| `--minRequired2DMotion` drops far more than it says: features of scale 10 must move 1024 times the value | The value is multiplied by 2 to the power of the scale | `av-matching/src/filtering.rs` |
| `homography_matrix` with `--guidedMatching` gives many more matches than there were: 80,000 from 14,000 on six Monstree images (upstream gives 150,000, matching many features to one) | Each feature takes the nearest one to where the homography puts it, whatever it looks like | `av-matching/src/geometry/guided.rs` |
| `--guidedMatching` with the other filters, and `--matchFromKnownCameraPoses`, can match one point to two places | Their matches do not pass the duplicate filter | `av-matching/src/geometry/guided.rs`, `known_poses.rs` |
| `homography_growing` lists pairs with no matches | A pair is kept whether a plane is found or not | `av-matching/src/geometry/growing.rs` |
| `--geometricEstimator loransac` only applies to `fundamental_matrix`; the other filters still use AC-RANSAC, now bounded to 20 pixels | The default bound is set for all | `plugins/alicevision` |
| `fundamental_with_distortion` solves for the distortion and then ignores it | The errors are measured without it | `av-multiview/src/fundamental.rs` |
| Between equidistant cameras, the probability of a chance match is not a probability (π is used as its logarithm) | No value was derived | `av-multiview/src/kernels.rs` |
| On images of odd width or height, undistortion is centred half a pixel off the middle | The centre is computed in whole pixels, and calibrations may rely on it | `av-camera/src/undistort.rs` |

### relativePoseEstimating

| What happens | Cause | Where |
| --- | --- | --- |
| With `--imagePairsList`, which Meshroom passes, every pair is estimated twice, once in each direction, and the two results need not agree | The list is read as pairs in both orders | `plugins/alicevision` |
| A pure rotation (`--enforcePureRotation`) is written with a zero translation and scored like any other pair | There is none to estimate | `av-sfm/src/relative_pose.rs` |

### sfmBootstrapping

| What happens | Cause | Where |
| --- | --- | --- |
| The first point cloud holds every track both images see in front of them, also those that do not fit the pair's model | Only the choice of the pair looks at `errorMax` | `av-sfm/src/bootstrap.rs` |
| The two directions of a pair, both present with `--imagePairsList`, can score almost alike (0.3% apart for the best pair of 41 Monstree images); which wins decides which camera is at the origin and which estimate of the pose is taken | Each direction is estimated on its own | `av-sfm/src/bootstrap.rs` |
| With one view whose pose is known, a pair holding it is taken, and the pose is then replaced | The first camera is always put at the origin | `av-sfm/src/bootstrap.rs` |
| Rigs are not taken into account: each view's pose is set as if it were alone, and two views sharing a pose overwrite each other | Sub-poses are not looked at | `av-sfm/src/bootstrap.rs` |

### nodalSfM

| What happens | Cause | Where |
| --- | --- | --- |
| A view that fits too few points when its turn comes stays without a pose, even if more points are found later | It is not tried again | `av-sfm/src/nodal.rs` |
| An observation that the robust estimation of a view's rotation leaves out does not come back, so many good ones of noisy features are lost | Only its inliers are added | `av-sfm/src/nodal.rs` |
| The estimation's threshold does not follow from a probability: as between equidistant cameras, π is used as the logarithm of one | No value was derived | `av-multiview/src/kernels.rs` (`RotationKernel`) |

### sfmExpanding

| What happens | Cause | Where |
| --- | --- | --- |
| `--maxReprojectionError` is not in pixels: an observation of a feature of scale 40 may be 160 pixels off at the default of 4 | The error is divided by the feature's scale | `av-sfm/src/filters.rs` |
| With no view posed, the program succeeds and writes nothing | Taken as nothing to do | `plugins/alicevision` |
| Landmarks of the input whose first observation is in no track are dropped | Landmarks are renumbered by the tracks they belong to | `av-sfm/src/expand.rs` |
| A focal length which has not moved at all counts as still moving, in the local adjustment | Its spread over its range is 0 / 0 | `av-sfm/src/local.rs` |

### sfmTransform

| What happens | Cause | Where |
| --- | --- | --- |
| The GPS alignment judges an inlier by the fourth power of its distance | The squared distance is squared again. The inliers chosen follow from it | `av-sfm/src/similarity.rs` |
| With few views with GPS (6, with one far off), no model is told from chance, and the alignment is the best one through three of them, not fitted to the rest | The best model is kept either way; only the inliers are dropped | `av-sfm/src/similarity.rs` |
| `auto`, the method Meshroom passes, ignores GPS with fewer than 10 such views | A fixed minimum | `av-sfm/src/align.rs` |
| With GPS positions that are no more exact than the cameras are apart, the heading is arbitrary: on Monstree (3 m spread, 2.9 m left after the best fit) other seeds, or a slightly different reconstruction, turn the scene by up to 155° | The alignment is taken however badly it fits. Upstream and the port turn alike for the same input and seed | `av-sfm/src/align.rs` |
| `from_markers` takes a landmark's marker number from the red of its color | Markers have no field of their own | `av-sfm/src/align.rs` |

### Bundle adjustment

| What happens | Cause | Where |
| --- | --- | --- |
| Far from the solution, the result depends on rounding: another digit in the input, or another number of threads, ends elsewhere | Ceres inverts each point's 3x3 matrix by cofactors, which loses accuracy when a point is seen under a small angle | `av-solver/src/schur.rs` |
| `fisheye1` distortion that starts at 0, as `cameraInit` leaves it, is never refined | The model is even in its parameter, so its derivative there is 0 | `av-camera/src/projector.rs` |
| In 360° images, an observation at one edge of a point projected to the other counts as an image width off, and is dropped as an outlier | Errors are measured in pixels, without wrapping around | `av-sfm` |

### Scenes and convertSfMFormat

| What happens | Cause | Where |
| --- | --- | --- |
| Without `--describerTypes`, every landmark is dropped. The port warns; Meshroom passes the option unless no type is selected | No types means none to keep | `plugins/alicevision` |
| With every part switched off, everything is exported | No flags is read as all of them | `plugins/alicevision` |
| With `--extrinsics false`, a scene with rigs cannot be read back | Views still name rigs that are not written | `av-sfmdata` |
| A scene written to `.ply` and read back is turned by half a turn about the x axis | Reading flips the sign of y and z, writing does not | `av-sfmdata` |
| `.baf` loses distortion and cannot describe rigs | The layout names poses, not views, in observations, and the views of a rig share a pose ID | `av-sfmdata` |

### depthMapEstimation (SYCL)

Found while building upstream's backend as the reference and porting it.

| What happens | Cause | Where |
| --- | --- | --- |
| SGM's optimised volume is wrong where costs add up past 255; on Metal the depth maps are bad (31 % of SfM points within 1 %, 83 % once fixed) | The SYCL port writes `TSim(a * i + cost) / (i + 1)` where CUDA has `TSim((a * i + cost) / (i + 1))`. Fixed in the port and patched in the baseline | `depthMap_sycl/sycl/planeSweeping/deviceSimilarityVolume.cpp` |
| SGM's backward paths start from the first slice, the far end, not the last. No effect on a whole image, whose margin is empty at both ends; it would have one on tiles. Fixed in the port | The same slice is copied for both directions, in CUDA too | `deviceSimilarityVolume.cpp`, `sycl_volumeAggregatePath` |
| On a tile away from the image's corner, the paths along rows would compare the wrong pixels' colours. Fixed in the port | The tile's x and y offsets are swapped, in CUDA too | The same |
| Each path resets the first slice of the optimised volume to "no value", over what the earlier paths put there. Kept | | The same |
| Whether pixels on the margin get a similarity at all depends on rounding, and the optimisation spreads the difference: the CPU and Metal builds pick another best depth on 5 % of pixels. Kept | The patch's centre is projected back to the pixel it came from and then compared with the margin | `sycl_volumeComputeSimilarity` |
| With the CPU and one GPU, the CPU may be chosen | The first of two devices is taken to be the accelerator. Patched in the baseline | `depthMap_sycl/computeOnMultiDevices.cpp` |
| The angle between neighbouring points can be NaN, which counts as flat | Rounding puts the cosine outside [-1, 1] and the guard tests for infinity. Clamped in the baseline's `float` build | `depthMap_sycl/sycl/matrix.hpp` |
| `--tileBufferWidth 0 --tileBufferHeight 0` still cuts a landscape image into tiles, and a buffer narrower than the image can count as one tile. The port compares width with width | The test for one tile compares the image's width with the buffer's height | `mvsUtils/TileParams.hpp`, `hasOnlyOneTile` |
| Where overlapping tiles disagree on whether there is a depth, the map gets one that none of them found: a surface in mid-air along the seam. Fixed in the port, which averages the tiles that have one | The `-1` of a tile without a depth is blended like a depth | `mvsUtils/mapIO.cpp`, `addSingleTileMapWeighted` |
| Depths along a seam come out too small or up to twice too large where tiles are less than twice the padding in size, or a last tile lies within the one before. Fixed in the port, which divides by the sum of the weights | The weights are taken to add up to one | `mapIO.cpp`, `weightTileBorder`; `mvsUtils/TileParams.cpp` |
| Merged depth and similarity maps always say in their header that the tile buffer was 1024x1024 with a padding of 64. The port writes what was used | They are written through the `writeMap` without tile parameters | `depthMap_sycl/depthMapUtils.cpp`, `writeDepthSimMapFromTileList` |
| `--refineEnabled false` still refines; it only leaves out the fusion | The option is bound to another setting than its name says | `main_depthMapEstimation.cpp` |
| Depth maps carry the color space of the photo (`colorInteropID`: sRGB). Not copied | OpenImageIO derives it from the view's metadata | `mvsUtils/mapIO.cpp` |
| `--exportIntermediateNormalMaps` aborts | An assertion in the copy of the SGM normal map | `depthMap_sycl/Sgm.cpp` |
| Which of two views that score the same is taken depends on the C library. The port takes them in the order of their view ids | `qsort` with a comparison that never answers "equal" | `mvsUtils/MultiViewParams.cpp`, `findNearestCamsFromLandmarks` |
| A view's weight in the choice per image drops to nothing below 2 degrees, not 1, and steps with whole degrees. Kept, so that the same views are chosen | The angle is passed as an `int` | `MultiViewParams::findTileNearestCams` |
| A depth a view does not reach still takes that view's first step | The nearest depth of its list is looked up, also when all are farther. Kept | `depthMap_sycl/SgmDepthList.cpp`, `computeRcDepthList` |
| With both scales above 1, the first level's blur reads outside the image at its top and left edges. Not ported yet | Negative coordinates converted to `uint` | `depthMap_sycl/sycl/deviceMipmapBuilder.hpp` |
| Refinement's smoothing of SGM's thickness gives every pixel with three neighbours that have a depth the thickness `min_inflate` times its own, whatever the neighbours' depths. At the defaults the two inflates are equal, so it makes no difference there. Fixed in the port, which follows CUDA | The SYCL port reads a pixel's own depth where CUDA reads the neighbour's | `depthMap_sycl/sycl/planeSweeping/deviceDepthSimilarityMap.cpp`, `sycl_depthThicknessSmoothThickness` |
| The optimisation of the refined depths reads and writes one buffer: a pixel's neighbours may or may not have taken their step yet, so what comes out depends on the order the threads run in. CUDA reads the last iteration's depths. The port does too; its similarities differ from upstream's CPU build's on most pixels (the depths on 3 % more than the fusion's), without being worse | The SYCL port has no second buffer | `deviceDepthSimilarityMap.cpp`, `sycl_depthSimMapOptimizeGradientDescent` |
| A pixel at the edge of a depth map is its own neighbour in that optimisation, which makes the direction to it undefined, and the angle NaN, which counts as flat. In the port a neighbour outside the map has no depth | The neighbours' coordinates are clamped to the map | `getCellSmoothStepEnergy` |
| With `--refineStepXY` above 1, the optimisation looks at the 3D points of the wrong pixels: it does not multiply its coordinates by the step. Fixed in the port | | The same |
| The depth map of SGM is upscaled with the ratio of the two maps' sizes, which drifts from the true one where a tile's size is not a multiple of it. The port divides the coordinates by the whole ratio of the scales | A float ratio of sizes | `sycl_computeSgmUpscaledDepthPixSizeMap` |
| Pixels masked by their alpha get a depth of -2 in the intermediate maps and the unblended output. The port's blended maps say -1, as for any pixel without a depth | `-2` is below the range the tile blending counts as a depth | `depthMap_sycl/sycl/planeSweeping/deviceDepthSimilarityMap.cpp` |

### meshing

| What happens | Cause | Where |
| --- | --- | --- |
| Two runs give two meshes: with the default `--seed 0` the helper points' noise is random. On Monstree's six views two runs' vertices differ by 0.7 mm in the median; the port's differ from either's by 2.4 mm. Any other seed gives the same mesh every time, in the port with any number of threads too | `random_device` | `fuseCut/PointCloud.cpp`, `addGridHelperPoints` |
| The pixel size filter runs in parallel on arrays it changes: a point reads the sizes other threads have set to -1 or not yet, so which points survive depends on the threads' order. Dropped points stay in the kd-tree at the origin and can take valid points near it with them. The port goes through the points in index order and builds the tree from the valid ones | | `PointCloud.cpp`, `filterByPixSize` |
| The vertices move while the depth maps are read, in the order the threads get to them; a depth's distance is that to where its vertex has got to by then, found in a tree of where the vertices were. The result depends on the order. The port measures every distance to where the vertices began the pass and averages the points that contribute | | `PointCloud.cpp`, `createVerticesWithVisibilities` |
| The same loops index the cameras with the loop's counter, not `cams[c]`; the same unless views are left out. The port uses `cams[c]` | | The same |
| The neighbour walk of a vertex compares a vertex's index with the number of cells and may reach the infinite vertex. The port skips it | | `fuseCut/Tetrahedralization.cpp`, `get_neighbors` |
| In ray marching, a vector's `.size()` is 3 (Eigen's number of rows) where a length is meant. Kept, so that the weights equal upstream's | | `fuseCut/GraphFiller.cpp` |
| The first step of the forcing of t-edges reads `geometry.facet.cellIndex` of a geometry that is not a facet (a union holding garbage). The port uses the cell the ray enters | | `GraphFiller::forceTedgesByGradientIJCV` |
| `MeshClean::cleanMesh` remaps the colours wrongly when it splits vertices. The port's meshes have no colours | | `fuseCut/MeshClean.cpp` |
| `main_meshing` defaults to 2 iterations of solid angle filtering, the library to 10; `--outputMesh,o` shares its short name with `--output,o`. Kept (the long name only) | | `main_meshing.cpp` |
| With `--estimateSpaceFromSfM false`, the box can be a mirrored one, whose rotation `boundingBox.txt` cannot hold. The port's never is; it holds the same space | The axes come from an eigenvalue decomposition with any sign | `fuseCut/Fuser.cpp` |
| The mesh is written through Assimp as `(x, -y, -z)` in single precision, `.obj` without a material file. Kept | | `main_meshing.cpp` |

### intrinsicsTransforming

- **The output tracks file is never written.** Upstream converts the tracks and drops them, although the option is required and Meshroom lists the file as an output. Fixed: the port writes it.
- **`--fakeFov` is taken as radians.** The default of 90 gives a camera of tan(45 rad), a field of view of 63 degrees, and the Meshroom node's range of 1 to 179 says degrees. Fixed: degrees. It matters only for an input that is not a pinhole.
- **A ray behind a pinhole camera lands in the image**, upside down, so an observation from a fisheye beyond 90 degrees off the axis is kept at a wrong place. Fixed: the port drops it.
- **`--type equidistant`** is accepted by the option and the Meshroom node, and then fails with "Invalid camera model". Kept.
- `--inputTracks` and `--outputTracks` are required upstream, although the template leaves the first empty. Optional in the port.

### exportImages

- **A failing image does not fail the program**: `processImage`'s result is ignored. Fixed: the port counts the failures and exits non-zero.
- **`--output` and `--outputSfMData` share the short flag `-o`.** Kept off the second in the port; `--outputSfMData` has the long name only.
- **A mask of another size than the image is ignored** without a message above debug level. Kept.
- **The frame ID is padded as a signed integer**: a view without a frame is named `-000000001`. Kept, since the names are what Meshroom's graph expects.
- **The written files say `colorInteropID` is `srgb_rec709_scene`** although the data are linear. Not reproduced.
- **The scene is saved only by the chunk that starts at 0**, so a chunked run of the node leaves the other chunks without one. Kept.
- Speed: the photos are exported through full resampling even where the target camera equals the source's, as upstream. On the six Monstree views, with the output on an internal drive, the port takes 1.35 s and 1.5 GB against upstream's 3.7 s and 1.1 GB; on the external drive both wait for the disk (11–12 s).

### meshFiltering

- **Smoothing always runs** (10 iterations by default, after a pass of `cleanMesh`), even if only filtering is wanted; `--smoothingIterations 0` turns it off. Kept.
- **`--smoothingSubset surface_boundaries` or `surface_inner_part` reads past the end of its list of movable points.** The list is made before cleaning splits points, and the points cleaning adds are looked up in it. Fixed: a split point moves as the point it is a copy of.
- **The last group of edges is never looked at** when finding the border of the surface (the loop ends without it), so a border edge that sorts last is missed. Fixed.
- **`--filteringSubset surface_inner_part` is every triangle with an edge shared with another**, which includes most triangles on the border. `surface_boundaries` on a surface without a border, or a smoothing subset on one, means everything. Kept.
- **A point at the origin, or a neighbour whose Laplacian is exactly zero, stops the point from moving**: upstream tests the value for zero, to tell "not computed". Fixed for the origin (the first Laplacian takes neighbours at the origin); a zero Laplacian still stops its neighbours, as it is none.
- **`--keepLargestMeshOnly` follows the neighbours as a walk around each point finds them**, which on the border starts in the middle of the fan and sees one side, so it can cut off triangles that are connected (17 of 71 000 on Monstree's six views, after the filters). Fixed: the port takes the connected pieces of the triangles.
- **The log of the output mesh's size is the input's** (it reads the mesh from before smoothing). Fixed.
- **Assimp numbers the points of the saved mesh by first use in the triangles** and drops the unused. Not an error, but the order is not the input's; the port does the same, so files compare point by point. The vertex coordinates are written with 9 digits upstream and the shortest that reads back here; the single precision values are equal.
- Sums over the neighbours of a point are in another order than upstream's (it walks the fan from where it starts): a few points differ by one step of single precision (44 of 37 000 by 2.4e-7 on the default run).

### texturing

- **Triangles that no chart contains stay in the first atlas** with the first texture coordinate at all three corners (the material id defaults to 0, and the mesh is rebuilt from the ids when subdividing is on). On Monstree 17 triangles. Kept, so the OBJ has the same faces; the texture there is meaningless.
- **The score of a triangle for a camera is cut to an integer** (a float is stored in an `int`), so cameras of the area 1.2 and 1.9 score alike. Fixed.
- **Texels with no colour of the first band get the sums of the higher bands**, which is garbage in the texture where nothing was drawn. Fixed: they stay black.
- **The accumulators are written by several threads at once** over the border texels of neighbouring triangles, so a texture differs between runs. Fixed: the port splits the rows between threads and draws in the same order each time.
- **The edges of a triangle that is cut three ways are ordered by a comparison that is not a strict weak order**, so the result depends on the sort's implementation. Fixed: the edges are ordered by length, then by their points.
- **The area of a projected triangle is Heron's**, which is NaN for a sliver that rounds to a negative root. Fixed: it counts as 0.
- **`EVisibilityRemappingMethod_enumToString` has Pull and Push swapped** in its names. The port reads and writes the names as the options document them.
- **Triangles are subdivided by a test of the length in single precision against a ratio of 0.45** and a target of `(points * ratio) as int` in single precision; the port keeps the arithmetic so the counts agree (1 431 triangles on Monstree at ratio 3).

### Panoramas

- **A robust estimation of a rotation or homography** has no upper limit for its error, and its expected share of chance matches is π rather than one worked out from the image. `--maxAngularError` has no effect.
- **Spherical photographs in rows** (`panoramaInit`) start at one pole and stop short of the other.
- **An equidistant camera** is shown only to 1.2 times half the field of view of the image's short side.
- **`panoramaCompositing`** blends one row more than the panorama has, and calls `removeNegativeValues` on logarithms, where it does nothing.
- **The distance to borders** in the graph cut leaves out the first and last column.
- **The preview** takes the nearest pixel, not a mean.

### sfmMerge

- **`simple_copy`** refuses scenes that both have a landmark of the same number, even with `--ignoreDuplicates`. As landmarks are numbered by tracks, that is nearly always so.
- **In the template for two sides**, the scene is not adjusted after it is merged, and its points are triangulated again from the tracks of each side alone, so none is seen from both.

### tracksMerging

- **A track with another feature in a view** that the merged track has already takes the place of the one there.

### keyframeSelection

- **Gray** is made with the weights of red and blue swapped.
- **The motion of a cell** is summed without the cell's first row and column, but divided by all its pixels.
- **Windows for the sharpness** do not start at the first pixel, and of the last row of them only the last is looked at.

### checkerboardDetection

- **The angle of a second corner** is checked twice, against the same neighbour.
- **The directions of a corner's edges** are fitted without the pixels on one diagonal of the patch around it.

### imageProcessing

| What happens | Cause | Where |
| --- | --- | --- |
| `--nlmFilter` reduces images to 8 bits, of linear colors, so dark areas get visible steps | OpenCV's filter wants bytes | `av-image/src/filters/non_local_means.rs` |
| `--claheFilter` cuts colors to 0 to 1 | OpenCV's conversion to L\*a\*b\* | `av-image/src/filters/lab.rs` |
| `--fillHoles` multiplies the colors by alpha, also where it is neither 0 nor 1 | So that hidden colors do not count | `av-image/src/filters.rs` |
| Poses and observations in the scene stay as they are when images are resized or turned. Ours warns | Only the views and cameras are updated | `programs/image_processing.rs` |

### colorCheckerDetection

| What happens | Cause | Where |
| --- | --- | --- |
| The outline of a chart can be off by some percent of a patch; the colors are those of the middle of each patch, so it rarely matters | OpenCV puts the outline around what it found by lines through the patches' corners | `av-calibration/src/color_checker/search.rs` |
| The mean color of a patch is that of its sRGB values, not of the light | The image is read in sRGB | `av-calibration/src/color_checker/mod.rs` |

## Fixed

### colorCheckerDetection and colorCheckerCorrection

- **The chart's colors** are taken from sRGB to linear twice, so every correction is too strong or too weak.
- **Other things are taken for a chart**, such as another chart (the ColorChecker Video) or the print on a bag, as OpenCV hardly looks at how bright patches are. Ours leaves out, with a warning, what is more than 10 off (CIEDE2000) after the best correction; charts are about 1 off, the wrong finds seen so far 26 to 32.
- **The Digital SG and the Vinyl chart** are measured in the places of the classic chart's 24 patches. Ours has the layout of each. OpenCV also finds the Digital SG upside down, as its table of colors goes down the columns and its places along the rows.
- **Which lines go around a chart** is left to rounding, and OpenCV looks at only a quarter of the corners. Ours looks at all and counts those on a line, so all computers find the same. On made-up pictures the outlines are a little closer to the true ones.
- **A color of the classic chart** (bluish green) has a sign wrong in OpenCV's table for the search.
- **The serial numbers** of body and lens are swapped in the file.
- **Charts partly outside of the image** give colors that are not numbers. Ours leaves them out.
- **A file without charts** crashes the correction. Ours leaves the images as they are and warns.
- **A folder as `--input`** has no images for the detection unless `--processAllImages 0` is given, as an empty filter fits nothing.
- **Images with the same name** in different folders overwrite each other with `--keepImageName`. Ours refuses to start, as it does if the output would overwrite the input.

### imageProcessing

- **`--storageDataType` has no effect**: the extension looked at is that of the output folder. EXR files are always written as floats.
- **`--parFilter`** is not looked at once images are resized for another reason: pixels are always made square. And the result can be wider than `--maxWidth`, which ours keeps to.
- **`--bilateralFilter`** takes its last two values as SigmaColor and SigmaSpace, but the help and Meshroom have them the other way round. Ours does as they say.
- **The clip limit of `--claheFilter`** is cut to a whole number.
- **`--contrast 0`** makes every value NaN. Ours leaves the image alone, which is what small factors come to. Contrast, noise and vignetting change alpha, too; ours only the colors.
- **`--exposureCompensation`** gives black or negative images if an exposure is not known. Ours leaves them alone and warns.
- **Lens correction** keeps the distortion in the camera, so that the next program removes it a second time. Chromatic aberration uses values that were never set if the metadata lack them, and makes images opaque.
- **`--reorient`** does not turn the camera's focal lengths, centre and lens model with the image, and leaves the orientation in the metadata of images turned by 180 degrees or mirrored, which are then turned again.
- **Sizes** can be a pixel too small (0.7 times 1000 is 699), and the camera's can differ from the image's.
- **Views without a camera** crash the first chunk.
- **`.jpeg` files** with `--outputColorSpace auto` are written linear, unlike `.jpg`.
- **Images with the same name** in different folders, such as a rig's, overwrite each other with `--keepImageFilename`. Ours refuses to start, as it does if the output would overwrite the input.

### checkerboardDetection (release 3.4.0)

- **Boards turned by about 45 degrees** are not found: the measure for corners, `|gxx·gyy − 2·gxy|`, vanishes there. Ours is the same for every direction.
- **Corners are up to 0.7 pixels off**, 0.36 on average: the fit takes the image at whole pixels but reckons with the places between. Ours are 0.02 to 0.15 off (`baseline/compare_checkerboards.py`).
- **Corners without a position** (NaN) come from places where the fit has no solution. Ours are dropped.
- **Angles** just below and just above a full turn count as far apart when the next corner of a board is looked for, and one candidate's rating stays that of the one before.
- **Nested boards**: the areas compared are those of crossed quadrilaterals, about 0, and one vote too few is counted.
- **The blurred image** is off by one pixel at its right border.
- **Corners beside the board** can become part of it if they are as evenly spaced, as where a black square touches the edge of the sheet. Ours drops those whose edges do not run along the board's.

### distortionCalibration (release 3.4.0)

- **Several boards in one image** make it fail. In ours each has its own place.
- **The squeeze** is found for each image alone, and the last one's is written. Ours is one for all images. How far a board's image may be shifted is nearly free, which leaves the squeeze open as soon as corners are not exact; ours prefers small shifts.
- **A small squeeze makes any fit look good**, as the distances of the corners are measured after it: from two real photos it became 0. Ours measures them before it.
- **The turn of the lens** is free, and one of 90 degrees with other coefficients may do as well. Ours avoids large turns.
- **Images without a pixel aspect ratio** in their metadata count as -1. Ours as 1.
- **Corners found in the full image** weigh less than those found only in the smaller ones, though they are more exact. Ours weigh more.
- **Lines** all start from 45 degrees, wherever they are, and the boards' main diagonals count twice.
- **Cameras without a checkerboard** are left as they are without a word. Ours warns, and fails if there is no board at all.

### keyframeSelection

- **Masks** spoil the sharpness instead of hiding a part: the sums over the image are masked, not the image. Ours leaves the masked pixels out.
- **Where the threads' blocks of frames meet**, the first frame's motion can be lost, depending on which thread is faster.
- **Where no frame of a part is sharp enough to score**, the first frame of the whole film is taken again. Ours takes the one in the part's middle.
- **Written EXR files** have sRGB values though they say linear. Ours are linear.
- **Rigs** of an SfMData input are lost.
- **The CSV file** grows with each run. Ours is written anew.
- **HDR videos**, as iPhones make them, are read as if they were ordinary ones, which gives pale colors. Ours are converted.
- **The frame numbers of a video's keyframes** come from the number in the video's own name, so those of `IMG_0048.MOV` are all 48. Ours are the frames' numbers in the video.
- **What a video says of its camera and lens** is not used. Ours takes the maker, model and focal length from it if none are given.
- **A video dropped into Meshroom** makes a `KeyframeSelection` that fails, as its `outputExtension` is `none` by default, which is not for videos. Ours sets it to `exr` then; the default is kept, as it is part of the cache IDs.

### applyCalibration, sfmTransfer, convertDistortion, meshDecimate

- **`applyCalibration`** reports success when the calibration has no intrinsic for a camera, and leaves that camera and those after it as they were; it crashes when a distortion that is called calibrated is not there. Ours says so and fails.
- **`sfmTransfer`** reports success when the file for `--outputViewsAndPoses` cannot be written.
- **`convertDistortion`** crashes on a distortion that is not `radialk3`, stops at the first camera that has none, and reports success where a conversion failed. Ours passes over cameras without one, and fails if one cannot be converted.
- **`meshDecimate`** ignores `--flipNormals`, and `--minVertices` if the mesh has no more points than that: it is then made smaller still.

### ScenePreview

- **Lens distortion** is ignored, so on photos that have some, as in the templates, the mesh is drawn beside what it shows. Ours is drawn where the lens puts it.
- **A point cloud given as the model**, as in the templates for nodal camera tracking, is not drawn: the landmarks of the file with the cameras are, and in these templates it has none. Ours draws those of the model.

### sfmMerge

- **`from_landmarks` mixes up cameras:** the same camera has the same intrinsic in both scenes, each with its own refinement. Upstream keeps the first scene's for all views, though the poses and points of the second only fit its own. The port gives the second's a new identifier where they differ.
- **`from_landmarks` drops** the second scene's rigs, survey points, priors and constraints, and does not notice poses with the same identifier. The port adds them, and fails on the latter.
- **Features are told apart** by view and number but not by describer type, so with several types landmarks can be taken for others.
- **Folders** of features and matches are copied as they are written in the second scene's file, relative to that file, not to the result's.

### tracksMerging

- **A file that cannot be read** is left out without an error.

### sfmTriangulating

- **The angle of a point** seen by cameras of a rig is measured from the rig, not the camera.

### sfmExpanding

- **Points in a line** are not caught when finding a pose from three: the test takes its second difference from the point (1, 1, 1) instead of the first point.
- **A scene that cannot be written** is reported as a success.
- **Depths in tracks** count with a deviation of 0.1 in the scene's units, whatever the distance, and without limiting outliers (`BundleAdjustmentCeres`, with the comment "10 cm ?"). That suits a room in meters; depths estimated for something far away pull too hard. Kept.
- **A depth of zero** in a track makes a point at the camera's center (`processTrackWithPrior` leaves out only negative ones). The port leaves it out.

### depthmapTracksInjecting

- **Depth maps that are missing or cannot be read** are skipped without a word, even all of them. The port warns, and fails if there is none at all or one is damaged.

### Panoramas

- **`panoramaPrepareImages`** removes intrinsics from the map it goes through, asks for one intrinsic but accepts two, and turns images by 90° the same way for both directions.
- **Rotations from an essential matrix** (`robustRelativeRotation_fromE`): a stray `;` ends an `if`, so the result of a failed estimation is used. From a homography, the determinant's root is taken as `pow(x, 1 / 3)`, which is `pow(x, 0)`.
- **Priors between rotations** look poses up by the ids of views, and pairs of views that share their poses use only the first pair's features.
- **Views not connected to the rest** get a rotation that means nothing. The port gives them none.
- **`L1_minimization`** weighs one side of its equations only, fails when the start is exact already, and takes a search that can go no farther for a failure.
- **The panorama's final direction** compares the first pose before with the first after, which need not be the same view's.
- **`panoramaInit`**: the fisheye circle's detector does not take the absolute value of a distance, and the contact sheet's keys lose their fraction.
- **`panoramaWarping`**: which tiles are drawn depends on which thread is first; columns that do not fill a tile are lost; the highest point of an edge is computed wrong; what a pinhole sees is bounded by its corners alone; and rays start from the camera's centre, though a panorama has only directions.
- **`panoramaSeams`** also matches folder names when it looks for images, and the graph cut reads the side of pixels that no image shows from outside its table.
- **`panoramaCompositing`**: regions divided by a scale can be a pixel short; `alpha` does not cut the weights as it cuts the images, so they belong to other pixels; labels are not looked for across the panorama's border; and the last digits depend on the order the threads end in.
- **`panoramaMerging`** never takes a tile that goes over the border from the one image that has all of it, and the result keeps the offset of the first part.
- **`panoramaPostProcessing`** takes the tile left of the border from one pixel off.

### sfmTransform

- **`auto_from_landmarks`** never counts the points it averages over, so it looks for principal axes among none, and only turns by 90°. The port takes the axes of all landmarks of the asked types; the flattest keeps the images' down, the widest their right. Its scale and centre are upstream's.
- **`auto_from_cameras_x_axis`**, turning towards the reference view, keeps the old translation, so the cameras' centre leaves the origin. The port turns the translation too.
- **The default reference view** of that method is meant to be the middle one in time. Upstream takes the last.
- **`from_depthmaps`** takes the median ratio one below its place for an odd count, and reads outside the list for a single ratio.
- **The GPS fit** is refined with numerical derivatives and stops short of the least squares: on 41 views with one position far off, positions differ by up to 1e-4 of the scene's size, and the port's squared error is the smaller (4.1085 against 4.1099 m²).
- **A cameras file that cannot be written** (`--outputViewsAndPoses`) is reported as a success.

### sfmColorizing

- **A scene that cannot be written** is reported as a success.

### Bundle adjustment

- **A locked focal ratio other than 1** has its derivatives the wrong way round: `fx` follows the step by the ratio and `fy` by 1, upstream says the opposite.
- **Results change with the number of threads.** The port's do not.
- **Everything behind a 360° camera is removed as an outlier** (`removeOutliersWithPixelResidualError` tests the depth along z for every camera model), and so is what a fisheye sees past 90 degrees off its axis. Fixed: for these cameras, a point is behind if it lies opposite the ray it was seen along. In a made-up 360° scene, 150 of 150 points stay, against 83.
- **A point on the axis of an equidistant camera, or at the pole of a 360° one,** gives derivatives that are not numbers (0/0). Fixed.
- **`radialk3pt` and `fisheye1` have the wrong derivative at the centre of the image**: that of no distortion, though both scale the image there. Fixed.

### depthMapFiltering

- **The counts of agreeing views are never cleared between two views** (`Fuser::filterGroupsRC` fills a map with `resize_with(n, 0)`, which does not reset a vector of that size). A pixel one view agreed with counts as agreed with by every view after it, so the filter keeps far more than it says. Fixed: each view counts for itself. On Monstree's six views at the defaults, 391 155 of 1 143 072 depths stay, against upstream's 559 542 (6 views, `--nNearestCams 10` takes the five others); the share of the SfM points that keep a depth drops from 84 % to 66 %. With the bug put back, the port's maps equal upstream's on every pixel but 0.5 % of one view's counts (a different order of views that score alike).
- **A view whose `_nmodMap.png` is there is skipped** and its filtered maps are not written, so a second run with other settings does nothing. The port always recomputes.
- **A map is taken to have the size of the view divided by the scale as integers**, so a depth map from a size that does not divide fails the size check. The port uses the size of the file.

### featureExtraction

- **Keypoints on the last row** of their octave have no descriptor in VLFeat. Upstream writes them with another feature's. The port drops them.
- **Descriptor values past 255** saturate. Upstream's conversion is undefined there and keeps the low byte on arm64.
- **`--relativePeakThreshold`** is used. Upstream ignores it and always takes 0.02.
- **`dspsift` with `NonExtremaFiltering`** ranks by the peaks. Upstream compares an array it never fills.
- **The contrast estimate** mirrors the image at its right border as at the others. Upstream is off by one column there.

### cameraInit

- **Intrinsics.** Upstream gives views one intrinsic if a 32-bit hash of their camera is equal. On macOS it is equal for focal lengths such as 24, 35, 50 and 70 mm, and for pixel aspect ratios such as 0.5, 1 and 2. The port compares the values.
- **Equal view IDs.** Upstream silently keeps one of the images. The port gives the second another ID and warns.
- **Sensor database.** For an image with a make and no model, upstream takes the first sensor of that make. The port finds none. For names that are only similar, the port does what the release 3.4.0 does.

### imageMatching

- **`--nbNeighbors 0`** pairs each image with all that follow it, as the help says. Upstream selects nothing.
- **`Mirror`** needs no features. Upstream stops without them, though it does not use them.
- **A list that cannot be written** is a failure. Upstream reports success.
- **Folders in the combined file** are relative to it. Upstream leaves them relative to the folder of B, so they break if the file is written elsewhere.
- **`SequentialAndVocabularyTree`**, Meshroom's default, pairs neighbours and alike images. Upstream empties the list before adding the tree's pairs, so from `--minNbImages` (200) images on it gives no sequential pairs: on 41 images, 19 of the 117 remain, those the tree found too.
- **`--nbMatches`** counts other images. Upstream counts the image itself, so each gets one fewer than asked, and 1 selects nothing.
- **Pairs found by one side only** are kept. Upstream drops one that only the image with the higher view ID found, if the other has no pairs of its own.
- **Two scenes** with the vocabulary tree: upstream never pairs an image with one of B that has a lower view ID; with `a/a+a/b` it takes B's only to fill up; and `--nbMatches 0` stops at as many matches as A has images. The port takes the best `--nbMatches` of each database, whatever their IDs.
- **Equal scores**, which are common, are broken by the lower view ID. Upstream's choice depends on how the C++ library sorts, so it differs between platforms.
- **`sift_float` descriptors** are read as the numbers they are. Upstream reads the file as bytes.

### featureMatching

- **Duplicate matches.** A point with several orientations is several features. Upstream means to drop matches between the same two points, but its ordering looks at the first image's point only and treats two that share x or y as equal: it drops matches between unrelated points (1 to 3% of them on Monstree), and by the same accident most of those that match one point to two places. The port keeps one match for each position in each image, the one with the best distance ratio (for guided homography matching, the closest to where the homography puts it).
- **`fundamental_with_distortion`.** Upstream's ten point solver returns the transpose of the matrix, so errors are measured against the wrong lines.
- **`fundamental_matrix`** takes each image's width for its height, when normalising points and weighing errors.
- **`essential_matrix`** counts a distance to a line with half its dimension, so large errors pass as significant: on six Monstree images upstream keeps every match of three pairs that the fundamental filter rejects. The port keeps fewer matches and pairs.
- **`--geometricError` with `essential_matrix`** is squared twice upstream.
- **Grid filtering** (`--useGridSort`) limits the cell number to 2 instead of 8, so the 3×3 grid is in effect three cells, two of them in the top row.
- **Matching from known poses** misses matches: it sorts epipolar lines into buckets along the image border, where a line crosses twice and a range of buckets cannot wrap around. It also checks the first camera's type twice and the second's never.
- **Equidistant cameras** have their distortion removed twice before the geometric filter. Guided matching then applies their ray geometry to pixels; the port does not guide those pairs.
- **A cubic with no constant term**, as the seven point solver can meet, gives upstream no root.
- **Chunks.** `ANN_L2` results depend on which pairs a process matches (FLANN's random trees are not seeded), and so do `CASCADE_HASHING_L2`'s (each first image draws new projections).
- **Threads.** `homography_growing` results vary from run to run with more than one.
- **`--savePutativeMatches`** crashes unless the folder `putativeMatches` exists. The port creates it.
- **`--exportDebugFiles`** looks views up by position as if it were their ID, so the picture stays empty.

### tracksBuilding

- **Track forks.** Where a track has two features of one view and `--filterTrackForks` is `False`, as Meshroom passes it, upstream keeps the one its union-find happens to list last. The port keeps the one with the most matches, of equals the one numbered first: see [features.md](features.md#track-forks).
- **Match files** are all files whose path contains `matches.txt`, so a folder of that name, or a file left half written under such a name, counts. The port takes files whose name ends with it.
- **Order of match files** is that in which three threads finish, which changes what `--maxNumberOfMatches` keeps of a pair that several files hold. The port reads them by name.
- **A match file that ends early** is not noticed: the list is filled up to its declared length with matches of feature 0. The port fails.
- **`--minInputTrackLength`** below 0 drops every track. The port refuses it.
- **A tracks file that cannot be written** is reported as a success.
- **Features in several folders:** the alphabetically last folder wins, where `featureMatching` takes the last one given. The port takes the last given in both.

### relativePoseEstimating

- **Score.** The spread of the points is measured in the reference image twice and in the next image never. The port takes both, so its scores differ. `sfmBootstrapping` does not read them; `nodalSfM` starts from the pair with the highest, and `globalRotationEstimating` weighs rotations by them.
- **Pixel probability** of a pinhole camera, which the estimation uses to judge chance fits: upstream divides one over the focal length in pixels by the focal length in millimetres, so it is too small by a factor equal to the focal length in millimetres (4 for an iPhone 7). The port takes the angle of one pixel. It matters when the estimation chooses the threshold.
- **A rotation that fits a point all but exactly** can give it an error that is not a number (the arc cosine of a number just past 1). Such a point is never an inlier, and can upset the ordering of the others. The port clamps the cosine.
- **The pairs file** is several JSON lists one after another once there are more than 1000 pairs, which is not JSON. The port writes one list; upstream reads either.
- **A pairs file that cannot be written** is reported as a success.

### sfmBootstrapping

- **The point on the threshold.** A pair's `errorMax` is the error of one of its points. Computed again it can come out larger in the last bit, and the point is dropped or kept by chance. That can move the median angle enough to swap the chosen pair. The port allows for rounding.
- **Pairs files** are all files whose whole path matches, so a folder named like one makes every file in it count, and one that cannot be read is skipped without a word. The port takes files named `pairs_<number>.json` and fails on a bad one.
- **The weight of the coarsest grid** in a pair's score wraps around to infinity. It only shows for points outside the image.
- **An unknown `--method`** ends in a crash.
- **A scene that cannot be written** is reported as a success.
- **`--method depth` with a first view that has a pose already** keeps that pose, though the points are placed as if the camera were at the origin. The port puts it there.
- **`--method depth` ignores the angles** (`minAngleSoftInitialPair` and the others): with depths the images need not be taken from different places. The same in the port.

### nodalSfM

- **Observations of a new point** by several views replace each other: only that by the view with the highest id is left, which may be the new view's own. How well views are tied together depends on their ids. The port keeps all that agree.
- **Points behind a camera** are taken for seen if their mirror image is where the camera saw something. The port takes only those in front.
- **Fisheye cameras** are treated as pinholes where the distance to an observation is measured, so good points are refused away from the middle. The port projects as the camera does.
- **Points seen by one view only** go into the first bundle adjustment, where they change nothing. The port drops them before.
- **Poses that are not at the origin**, in a scene that has some already, are kept in the adjustment, though the points are made as if they were. The port moves them to the origin and warns.
- **The bundle adjustment's option for points on a sphere** (`REFINE_STRUCTURE_AS_NORMALS`) is read nowhere: points may leave the sphere, which does no harm. The same in the port.
- **Files of pairs** as in `sfmBootstrapping`, and **a scene that cannot be written** is reported as a success. The port fails.

### convertSfMFormat

- **Relative folders.** `featuresFolders` and `matchesFolders` are written relative to the input file, even when the output is in another directory. The port makes them relative to the output.
- **Ancestors.** `convertSfMFormat` drops them even with every part enabled, because it never passes the `ANCESTORS` flag.
- **Camera centres.** Upstream stores rotation and translation and recomputes the centre when saving, which moves it by about 1e-14 (relative). The port keeps the centre as read.
- **Dots in metadata keys.** Upstream writes such a key as nested objects and reads it back as an empty value. The port writes it as it is, and joins nested ones again.
- **Unreadable output.** With `--observations false`, upstream writes a `.sfm` file that it cannot read. The port writes an empty entry, which both can read.
- **White list.** The port keeps a removed view's pose if a kept view uses it, and drops landmark references to removed views.

### USD

- **Rig views.** Upstream does not store whether a rig view's pose is independent, and reads every view back as independent. The port adds `av:isPoseIndependant`, which upstream ignores.
- **Distortion initialisation mode.** Upstream loses it; the port adds `av:distortionInitializationMode`.
- **Equidistant cameras.** Upstream's reader gives them the focal length of x for both axes. The port keeps both.
- **Observations.** Upstream writes them even with `--observations false`. The port leaves them out.
- **Constraints and ancestors.** `convertSfMFormat` drops both (it passes neither flag). The port keeps constraints with `--structure`, filtered like landmarks by view and describer type, and ancestors with `--views`.
- **Pose matrices.** Upstream inverts a general 4×4 matrix when writing and reading. The port transposes the rotation, which is exact; the two differ in the last bits.
- **Missing landmark layer.** The port fails rather than loading a scene without its landmarks.

### PLY

- **Precision.** Upstream writes text files with six significant digits. The port writes as many as the `float` values need, so text and binary files hold the same numbers. Its reader also keeps `double` coordinates, which upstream rounds to `float`.
- **Input to `convertSfMFormat`.** Upstream drops every point of a `.ply` input: they have no describer type, and `--describerTypes` cannot name that. The port keeps them, without filtering, as type `unknown`, which upstream can read.
- **Colours out of range.** Upstream's reader lets them wrap around; the port clamps them.
- **Binary output** is asked for by `.bin.` in the file name. Upstream looks for it in the whole path.

### Mesh files (OBJ, FBX, glTF, GLB, STL, PLY)

- **Text or binary.** Upstream's Assimp writes `stl` and `ply` as text. The port writes them as binary (a mesh of seven million triangles is over a gigabyte as text); `--asciiMesh true` on `meshing`, `meshFiltering` and `texturing` (not in upstream) gives the text back. `fbx` is binary in both.
- **PLY texture coordinates.** Assimp declares them as the colour properties `red`, `green`, `blue` and `alpha`, which no reader takes as texture coordinates. The port writes the properties `s` and `t`.
- **Flat shading in glTF and GLB.** Upstream has Assimp generate normals (`aiProcess_GenNormals`), which gives one normal for each triangle and no point shared between triangles. The port writes the same: Qt 3D shades the mesh faceted as it does upstream's.
- **A material named `DefaultMaterial`.** Upstream's `Mesh::save` leaves Assimp's default name, and its own `Mesh::load` then crashes reading such a glTF or GLB back. The port names the default material `material`.
- **Node transforms.** A glTF or FBX file's nodes may move, rotate or scale their meshes. Upstream ignores that when it reads, and so does the port.

### Alembic and animated cameras

- **`mvg_sensorSizeMm` loses precision.** The exporter writes it from `float` locals, so a width of 4.89 becomes 4.8899998664855957. Fixed: the port writes the double.
- **View ancestors are lost on a round trip.** The exporter writes `mvg_ancestorsParams`, the importer reads `mvg_ancestorImagesParams`. Fixed: the port reads both.
- **Landmark ids are lost on import** (renumbered from 0). Fixed: the port writes the real ids to `.pointIds` and keeps them when they are unique; files without it are renumbered as upstream does.
- **Colours are truncated** (`color * 255`) when read. Fixed: rounded.
- **The first focal length is computed from the sensor's width** on import, not its larger side. Fixed: the larger side, as everywhere else.
- **`exportAnimatedCamera` and `exportAlembic` cast every camera to `Pinhole` unchecked**, which is undefined behaviour for an equidistant camera. Fixed: such a camera is skipped with a warning.
- **`convertSfMFormat` never passes the ancestors flag**, so a conversion to `.abc` drops ancestors and view ancestors. Kept (the port's `save` has the flag; the program does not set it).
- **Object hashes are zeros** in the archives the port writes; no reader checks them.
- **`_ai_AlembicVersion` says `alicevision-rs (Ogawa)`**, not Alembic's own version text.
- **`CameraPose ==` ignores `removable`**, so a scene and its abc round trip compare equal where only that flag differs. Kept.

### BAF (written by upstream, read by nothing)

- **Precision.** Upstream writes six significant digits. The port writes every number in full.
- **Image list.** Upstream names `<name>_imgList.txt` after the temporary file it renames the scene from, so the list is left under a random name.
- **Rig views.** Upstream gives a view that depends on its rig the rig's pose. The port gives it that camera's own pose.
- **Parts.** Upstream ignores which parts are selected. The port leaves out what is not.
- **Failures** to write the main file are reported; upstream reports only those of the image list.

### Ground truth datasets

- **Projection matrices (`.bin`).** Upstream computes the pose as `Kᵀ P` where it needs `K⁻¹ P`, and leaves the camera 0×0 pixels, so the pose is wrong and the focal length infinite. The port gives the camera the size of the image.
- **Image paths.** Upstream keeps them relative if the folder was given that way. The port makes them absolute.
- **Two images with one number.** Upstream silently gives one view both. The port fails.
- **Long numbers.** A view ID is the first number in the image's name. One that does not fit 32 bits is cut off upstream; the port fails.

### HDR brackets

- **A run of exposures at the end of a longer one is never found.** When grouping brackets, `extractIndex` looks for a group's exposures inside a longer run but stops one start short, so the last place is not tried and those images are dropped. The port tries every start.
- **Brackets that do not rise or fall** (0, −, +, as many cameras take them) are found as overlapping pairs when their number is automatic. Kept, with a warning; `--nbBrackets` helps.
- **With `--nbBrackets`** upstream leaves the images of a group in the order of their names, though everything after expects them by exposure. The port sorts them. A number that does not fit the number of images fails.
- **Automatic method, color space and weight.** Upstream decides them by the first image a run comes across and keeps them for every camera, so they can depend on the chunk. The port decides for each intrinsic, by its first group.
- **`--meanTargetedLumaForMerging`** is converted from sRGB again for each further intrinsic upstream. The port converts it once.
- **Luminance statistics.** Upstream writes a group's images without samples first, which shifts the others to wrong exposures. The port writes them in the order of the exposures.
- **The brightest usable bracket is never chosen** as the reference automatically: the search stops one short. Kept.
- **Groups of one image.** Upstream's calibration fails on them. The port writes a linear response.
- **`--byPass` with several brackets** fails in upstream's merging. The port chooses the image to go on with, and leaves its path and color space as they are.
- **Grossberg's method.** Upstream weighs the conditions that keep the response rising by a first solution, and its solver can never drop the first condition it takes. The port solves the problem as stated.
- **Laguerre's method.** Upstream looks up exposure ratios by `double` keys with `float` values and finds 0 unless they are exact, so the response is practically always linear; its table also ends early, and its start can lead to a wrong minimum. All fixed. The model still cannot describe every camera: with sRGB images three stops apart, it finds no usable response, and the port fails with a message.
- **No samples at all.** Upstream writes a response of `NaN`. The port fails.
- **Images of different sizes in a group** are read out of bounds upstream when merging. The port fails.
- **Highlight correction.** Upstream's blur mirrors the right border one pixel off. Fixed.
- **`--keepSourceImageName`** with images of the same name in several folders overwrites them upstream. The port fails.
- **Saturated images still count a little** in the merged image, which darkens or brightens highlights by a few percent. Kept.

### SfM JSON (`.sfm`)

- **Uninitialised landmark type.** Upstream fails on such a landmark, which it can get from a `.ply` or `.usd` input, because it has no name for the type. The port writes `unknown`.

### LiDAR

| What happens upstream | Cause | Where |
| --- | --- | --- |
| `importE57 --maxDensity` leaves holes and thin spots where a scan is denser than asked for: of the example `pump` 94 000 points are left at 1 cm, where 215 000 can be that far apart | A point is dropped for any neighbour nearer to its scanner, even one that is dropped itself. The port only counts neighbours that stay | `av-fusecut/src/scans.rs` |
| `importE57` leaves out scans without rows and columns, with spherical coordinates or without intensities, with an error in the log, and succeeds | Not needed: the port reads them | `av-ingest/src/scans.rs` |
| `importE57` leaves out a file it cannot read and all files after it, and succeeds | Taken for the end of the list | `av-ingest/src/scans.rs` |
| `importE57 --minIntensity`, from 0 to 1, has next to no effect on scans whose intensities are in another unit | Compared as they are. The port brings them to 0 to 1 by the limits in the file, if those go beyond 1 | `av-ingest/src/scans.rs` |
| `lidarMeshing --boundingBox` (Meshroom's `Custom Bounding Box`) does nothing | Never used. The port only takes the points inside | `programs/lidar_meshing.rs` |
| A region without a surface ends `lidarDecimating` with an error | An empty mesh is one. The port leaves it empty | `programs/lidar_decimating.rs` |
| `sfmPoseInjecting` and `sfmSurveyInjecting` without a file succeed but write no scene, so the next node fails | They stop early. The port copies the scene | `programs/sfm_pose_injecting.rs`, `programs/sfm_survey_injecting.rs` |
| `sfmPoseInjecting` gives a pose to the wrong view, or to none, where a view's pose has another id than the view | Set by the view's id. The port takes the pose's | `programs/sfm_pose_injecting.rs` |
| `sfmBootstrapping --method mesh` files what the view it locates sees under the pair's second view, also when it located the first | Always the second. The port takes the one it located | `av-sfm/src/bootstrap.rs` |
| `sfmBootstrapping` reports a mesh that cannot be read as a success | The error code is returned as `true`. The port fails | `programs/sfm_bootstrapping.rs` |
| Tracks with depths and a mesh add a depth residual to points held on the mesh, with the wrong number of parameters | Such points have two, not three. The port leaves the residual out | `av-sfm/src/bundle.rs` |
| Where a camera hardly moves, all cameras together can slide along the mesh, also the one whose pose was given: 1.8 cm at a distance of 7 m in a test, below 5 mm with the pose locked | The given pose is adjusted like the others. The same in the port; `sfmPoseInjecting --lockPoses` (off by default, also in the template) holds it | `av-sfm/src/expand.rs` |
| `maskEroding` takes a pixel too many to the right of a hole that touches the top edge, in the rows within the radius of it | The running count of the first row is not written where the mask is not set. The port erodes the same everywhere | `programs/mask_eroding.rs` |

## Meshroom

| What happens | Cause | Kept or fixed |
| --- | --- | --- |
| A node's cache folder name depends on how Python writes its values (`1e-05`, `True`, `['a']`) | It is the SHA-1 of `str()` | Kept: projects share caches |
| A node linked to a disabled output is given the output's unfilled template, which it fills with its own folder, and an ID made from the path the output had while enabled | A disabled output is not updated, neither on editing nor on opening a project | Fixed: the output is empty, so such a node gets another ID than upstream's |
| With `{` or `}` in a name that an output path is made from (`panoramaName`), the path is not filled in, and linked nodes see the path from before the name was changed | The name is read as part of the template, and the failure leaves old values | Partly: the template stays unfilled as upstream, the old values are not kept |
| Opening a project with a number linked into a list (`mmFocals`, `nbViewsPerLine`) turns the node into a "compatibility node" and can empty the value | The link is checked against the list's element type as if it were a value | Fixed: the link works |
| A `-0.0` typed where the default is `0.0` makes a "UID conflict" when the project is opened again | A value equal to the current one is not assigned, and `-0.0 == 0.0` | Fixed: the saved value is used, so the ID stays |
| Project and template files can hold `NaN` and `Infinity`, which are not JSON | Python's `json` writes them; a shipped template has `NaN` in its shapes | Kept: read, and written back as they are |
| The output images path of `ImageProcessing` keeps naming the old cache folder after a project has moved | It is made from another output's filled-in path, and a stored output is used as it is | Kept for now: fixing it changes the ID of anything linked to that output |
| An output path made from an expression keeps its old value in a project opened again, though the values it is made from change | A loaded output keeps the template stored in the file, which only a new node computes again | Kept: saved files are upstream's, and cache folders stay |
| The node descriptions a project file stores can differ between files with the same node types, as values of a description that are computed (`SfMTransform`'s) are written as the last node of each type has them | They are evaluated on a node rather than on the type | Kept: saved files are upstream's |
| The gallery's camera tooltip can show the lens as the camera: "Model: iPhone 7 back camera 3.99mm f/1.8" | `IntrinsicsIndicator.qml` takes the first metadata key that ends with the name, so "Make" finds `Exif:LensMake` and "Model" `Exif:LensModel` when they come first | Fixed: the key itself, then `Exif:`, then another namespace |
| `SfMBootStrapping` is never the reconstruction shown in 3D | Upstream's list of such nodes spells it `SfMBootstraping` | Fixed |
| The 3D viewer opens on SfMTransform's points, which have no colours, though the photogrammetry template colours them next with `SfMColorizing` | `SfMColorizing` is not in upstream's list of nodes whose result is shown first (`activeNodeCategories["sfm"]`) | Fixed: it is, so the coloured points are shown |
| With several describer types, the features overlay marks features as landmarks and joins them into tracks with the landmarks and tracks of every type: each type's feature numbers index the others' features | QtAliceVision's `FeaturesViewer::updateReconstruction` never compares the describer types | Fixed: each type's own |
| A track through a view missing from the SfMData is placed after the last frame | Its frame is `UndefinedIndexT`, the largest index | Fixed: such views are left out of the track's path |
| After a node fails, the nodes left to compute that do not depend on it stay submitted, and computing them again is refused as a conflict until their status is cleared | The task manager clears only the nodes after the one that failed | Fixed: all those left go back to not computed |
| `SfMChecking` on a scene without views fails with a Python `ZeroDivisionError` | It divides by the number of views | Fixed: it fails saying the scene has no views |
| The scenes `SfMFilter` writes lose the images the views were derived from (`ancestors`) | `SfMData`'s copy constructor leaves `_ancestors` out | Fixed: they are kept |
| `ExtractMetadata` fails or reads another file for images whose path has a space or a character a shell treats specially | It runs ExifTool through a shell with the path unquoted | Fixed: ExifTool is run without a shell; its arguments are split as a shell would |
| `ExtractMetadata` with `insertInSfm` leaves out the first tag ExifTool lists, and crashes on a line without `:` | It skips the first line, meant for ExifTool's version, whatever the arguments made it | Fixed: the version line is skipped by its name, lines without `:` are ignored |
| The undo entry of an import is named after all the images of the `CameraInit` ("Add 40 Images" for 2 added to 38) | `onIntrinsicsAvailable` counts the views it sets | Fixed: named after the images added |
| In the SfM statistics, every bin of a histogram but the first is drawn to the right of where it starts, the last at the histogram's end: the reprojection errors of `[0, 0.2)` are drawn from 0, those of `[3.8, 4]` at 4 | `Histogram::GetXbinsValue` spaces `n` bins over `n - 1` intervals | Fixed: each bin at its start |
| The SfM statistics of a view whose landmarks are seen by views without a pose would throw | `computeResidualsHistogram` and `computeResidualsPerView` ask every observing view for its pose | Fixed: such observations are left out |
| Without the total memory in a statistics file, the RAM chart is titled with its highest reading, a percentage, as GB ("RAM Max Peak: 67.7GB") | `StatViewer.qml` takes the peak of `ramUsage` for the total | Fixed: "RAM Max Peak: 67.7%" |
| The statistics charts of a long computation leave out readings, and their CPU average is of other readings than the cores' | `StatViewer.qml` thins a curve to 500 points by stepping its index by the step twice, and averages with the first core's step | Fixed: every reading is drawn |
| The help of `meshroom` says `PROJECT` can be a folder of images, and such a folder is refused | Only a file is accepted | Kept |
| A number of brackets set by the user on an HDR node (`userNbBrackets`) is ignored when it is valid, and used only when it is not a multiple of the number of images | The `update` of the `LdrToHdr` nodes tests for error messages where it means their absence | Fixed: a number set by the user is used, so such nodes get another ID than upstream's |
| Detecting the brackets of an HDR node fails on images whose metadata has an aperture but no f-number | `findMetadata` gives the text of the value, which is halved as a number | Fixed: the aperture is read as a number |
| The home page can show a project's status from another cache folder than the one the project uses when opened, when its header names only one of `absoluteCacheDir` and `relativeCacheDir` | `projectInfo.cacheDirectory` takes either alone; `Graph._deserializeCacheDir` needs both | Fixed: the home page reads the folder that opening uses |
| `CopyFiles` leaves out inputs that do not exist without a word, and so files whose path has `[` in it | Every input is read as a pattern by `glob`, which finds nothing | Fixed: a path that exists is taken as it is, and an input nothing is found for is a warning in the log |
| `CopyFiles` keeps only the last of several input files with the same name | All are copied to the same place | Fixed: it fails, naming both |
| The template `cameraTracking` makes no mesh: `SfMTriangulation` gets keyframes without poses, so finds no points | It is linked to the input of `SfMTransfer`, not to its output as in the other templates | Fixed: linked to the output |

### ImageSegmentationSam3 (mrSegmentation)

Fixed:

- **The object templates** (`photogrammetryObject` and its variants) ask for `main`, which finds nothing: the plain and the turntable one, which invert the masks, mask nothing, and the two-sided one masks everything. Ours have an empty prompt, for the user to fill in: `hand` where hands hold the object, for example. **An empty prompt** masks nothing in ours, inverted or not, and needs no model; upstream's finds nothing then, which masks everything unless inverted.
- **The template for two sides** has 120 photos of its author's in the second `CameraInit`, which only exist there. Ours has none.
- **The turntable template** gives the masks' folder to `FeatureExtraction` but leaves its `maskExtension` at `png`, while the masks are EXR, so they are not found. Ours says `exr`.
- **Images whose names are the same** in different folders overwrite each other's masks; ours stops and says to turn off `keepFilename`.
- **Pixels that are not square** are corrected after the image was turned, so along the wrong side of one turned by 90 degrees.

### VideoSegmentationSam3 (mrSegmentation, and Meta's SAM 3 that it runs)

Fixed:

- **Only the first line of the prompt** counts, though the node says one item per line. Ours follows all of them.
- **An empty prompt** stops the node with an error. In ours nothing is masked, as in the image node.
- **Going backward**, of two masks that cover each other, one that was never hidden before loses against one that was. Ours keeps both, as forward.
- **Two that are followed but are the same** are not noticed as such where they overlap by 80 % or more, because what is ambiguous for corrections is left out of that check too. Ours notices, as Hugging Face's port does, and drops the later one.
- **Things that appeared in the same image** are treated as one: when one of them is corrected, the others' masks count as given too, and how well one was seen decides for all what is remembered. Ours treats each on its own, as Meta's code does what is alone.
- **The order of the images** is that of their names, so `10` comes before `9`. Ours takes the frames' numbers, if all have one of their own.

Different: the colors in the colored masks, but for the first three.

## Not ported yet

To be fixed when color profiles (DCP) are ported:

- **`imageProcessing`** decides whether to correct the color temperature before it knows how the RAW images are read, so `--correlatedColorTemperature` never applies.
