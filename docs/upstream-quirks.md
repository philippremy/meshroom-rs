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
| With two scenes, `Sequential` only pairs images of A with each other, whatever `--matchingMode` says | B is not used | `crates/alicevision` |
| With `--removeDuplicates false`, images are paired with themselves, and pairs appear in both orders | A view in both scenes counts for each | `av-matching/src/image_matching.rs` |
| `--outputCombinedSfM` has no landmarks, even if a scene had them | Only views, intrinsics, poses and surveys are read | `crates/alicevision` |

### Scenes and convertSfMFormat

| What happens | Cause | Where |
| --- | --- | --- |
| Without `--describerTypes`, every landmark is dropped. The port warns; Meshroom passes the option unless no type is selected | No types means none to keep | `crates/alicevision` |
| With every part switched off, everything is exported | No flags is read as all of them | `crates/alicevision` |
| With `--extrinsics false`, a scene with rigs cannot be read back | Views still name rigs that are not written | `av-sfmdata` |
| A scene written to `.ply` and read back is turned by half a turn about the x axis | Reading flips the sign of y and z, writing does not | `av-sfmdata` |
| `.baf` loses distortion and cannot describe rigs | The layout names poses, not views, in observations, and the views of a rig share a pose ID | `av-sfmdata` |

## Fixed

### featureExtraction

- **Keypoints on the last row** of their octave have no descriptor in VLFeat. Upstream writes them with another feature's. The port drops them.
- **Descriptor values past 255** saturate. Upstream's conversion is undefined there and keeps the low byte on arm64.
- **`--relativePeakThreshold`** is used. Upstream ignores it and always takes 0.02.
- **`dspsift` with `NonExtremaFiltering`** ranks by the peaks. Upstream compares an array it never fills.
- **The contrast estimate** mirrors the image at its right border as at the others. Upstream is off by one column there.

### cameraInit

- **Intrinsics.** Upstream gives views one intrinsic if a 32-bit hash of their camera is equal. On macOS it is equal for focal lengths such as 24, 35, 50 and 70 mm, and for pixel aspect ratios such as 0.5, 1 and 2. The port compares the values.
- **Equal view IDs.** Upstream silently keeps one of the images. The port gives the second another ID and warns.
- **Sensor database.** For an image with a make and no model, upstream takes the first sensor of that make. The port finds none.

### imageMatching

- **`--nbNeighbors 0`** pairs each image with all that follow it, as the help says. Upstream selects nothing.
- **`Mirror`** needs no features. Upstream stops without them, though it does not use them.
- **A list that cannot be written** is a failure. Upstream reports success.
- **Folders in the combined file** are relative to it. Upstream leaves them relative to the folder of B, so they break if the file is written elsewhere.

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

### SfM JSON (`.sfm`)

- **Uninitialised landmark type.** Upstream fails on such a landmark, which it can get from a `.ply` or `.usd` input, because it has no name for the type. The port writes `unknown`.

## Not ported yet

To be fixed when the vocabulary tree is ported (`imageMatching`):

- **`SequentialAndVocabularyTree`**, Meshroom's default, gives no sequential pairs: converting the tree's matches empties the list first. From `--minNbImages` (200) images on, it selects what `VocabularyTree` alone does. Seen with the baseline.
- **`--weights`** is ignored: the flag that would load the file is never set.
- **`--nbMatches`** counts the image itself among its matches, so each gets one fewer than asked, and 1 selects nothing.
- **Pairs are lost:** one that only the later view found is dropped if the earlier view has no pairs of its own.
