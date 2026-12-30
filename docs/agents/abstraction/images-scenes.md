# Images, video and scene formats

Part of the [analysis of abstractions](README.md), which says how the parts fit together and settles where two of them propose the same.

Crates: `av-image`, `av-imageproc`, `av-video`, `av-alembic`, `av-sfmdata`, `av-ingest`, `av-hdr`, `av-panorama`. Paths without `crates/` or `plugins/` in front are below `crates/`; `P/` is `plugins/alicevision/src/programs/`.

All "Saves" are estimates from counted lines, not from a finished change. Unit tests that build the changed types also have to be edited; they are not counted. The signatures of proposals 1, 2, 3, 6 and 9 were tried in a small standalone program which compiles with plain `rustc` and passes its assertions. It is a sketch with toy bodies: it shows that the types work, not that the real code gives the same files.

Overall: the crates are already in good shape (few long argument lists, no transliterated class trees). What is written many times is not algorithms but what surrounds them: a buffer with its size, a file that must appear whole, and a scene record with all fields spelled out.

| | Proposal | Lines saved | Verdict |
|---|---|---|---|
| 1 | One `Image<T>` | about 250 | do it |
| 2 | One EXR writer over a pixel trait | about 130 | do it, after 1 |
| 3 | One way to write a file whole | about 70 | do it |
| 4 | One function for taking a lens's distortion out | about 70 | do it, after 1 |
| 5 | Constructors for scene records | about 90 | do it |
| 6 | Alembic: one typed constructor instead of 13 | about 120 | do it |
| 7 | Alembic scene reader: typed properties, no dead `parts` | about 100 | do it |
| 8 | Algorithms and settings that sit in programs | about 0 | do it, step by step |
| 9 | One reading loop for the video decoders | about 40 | worth trying |
| 10 | A type for color spaces, one place for headers | about 40 | worth trying |
| 11 | Decoded pixels: use what exists | about 25 (65) | do the first half |
| 12 | Errors: path once | about 40 | worth trying |
| 13 | What a C API needs that no refactoring here gives | adds lines | decide before the API |
| 14 | One schema for all scene formats | unclear | not worth it |

### 1. One `Image<T>` in `av-image`

- **Now:** The same three fields, width, height and a vector, are declared again and again:
  - `av-image`: `GrayImage` pixels.rs:20, `RgbImage` pixels.rs:58, `Mask` pixels.rs:132, `Map` map.rs:12, `Map8` map.rs:84, `RgbaImage` rgba.rs:14, `LinearImage` linear.rs:53, and private `Srgb` linear.rs:11, `Stored` linear.rs:85, `Developed` raw.rs:14.
  - Elsewhere: `Frame` av-video/src/lib.rs:60, `Raster<T>` av-panorama/src/raster.rs:8, `Polar` av-panorama/src/circle.rs:190, `Plane` av-keyframe/src/flow.rs:26, `Image3` av-mesh/src/texturing.rs:94, `Prepared` av-calibration/src/color_checker/prepare.rs:10, a plane in av-calibration/src/checkerboard/corners.rs:23, `Images` P/hdr.rs:296.
  - Without a type: `(pixels, width, height, channels, ...)` in resize.rs:11, 74, 100 and fill.rs:10, 29; `(&[[f32; 4]], (usize, usize))` in the filters, remap.rs and `av-imageproc`; labels as `(usize, usize, Vec<u32>)` map.rs:35.

  `GrayImage` and `Map` are the same type under two names, as are `RgbImage` and `Frame`; `RgbaImage` and `LinearImage` hold the same content, one in fours and one flat.
  The cost is at the seams, where a value is only repacked: av-keyframe/src/selection.rs:348 (`Frame` to `RgbImage`), P/warped.rs:81 and 87 (`Map` and `RgbaImage` to `Raster`), P/hdr.rs:273, pixels.rs:41, 68, 149, linear.rs:22, 40, 77, rgba.rs:61, 96, circle.rs:104. `resize_with` works on flat floats, so every colored caller flattens and then copies the result back into pixels: av-imageproc/src/lib.rs:223, av-calibration/src/checkerboard/mod.rs:144, av-mesh/src/texturing.rs:137, P/panorama_seams.rs:176.
  The row loop `par_chunks_mut(width.max(1)).enumerate().for_each(|(y, line)| for (x, out) in line.iter_mut().enumerate()` stands in 11 places in these crates that compute one pixel from its position or start from it (map.rs:131, filters.rs:75, 140, 180, 256, filters/bilateral.rs:57, av-imageproc lib.rs:268, 279, 412, av-hdr/src/merge.rs:169, circle.rs:229), and again in programs. Some guard against a width of 0 (`par_chunks_mut` panics on it), some do not.
- **Proposal:** `Raster<T>` already is the right type. Move it to `av-image` as `Image<T>`, with its `from_fn`, `rows_mut`, `at`, `row`, `cut`, and use it everywhere above. `Region`, `doubled` and `smoothed` stay in `av-panorama` (as an extension trait or free functions, since they are the panorama's pyramid filter).

  ```rust
  pub struct Image<T> { width: usize, height: usize, pixels: Vec<T> }   // fields private
  impl<T> Image<T> {
      pub fn new(width: usize, height: usize, pixels: Vec<T>) -> Result<Self, WrongSize>;
      pub fn size(&self) -> (usize, usize);
      pub fn map<U: Send>(&self, f: impl Fn(&T) -> U + Sync) -> Image<U>;
  }
  impl<T: Copy + Send + Sync> Image<T> {
      pub fn from_fn(width: usize, height: usize, f: impl Fn(usize, usize) -> T + Sync) -> Self;
      pub fn rows_mut(&mut self) -> impl IndexedParallelIterator<Item = &mut [T]>;
  }
  impl<const N: usize> Image<[f32; N]> { pub fn resized(&self, size: (usize, usize), filter: Filter) -> Self; }
  pub type Gray = Image<f32>;  pub type Rgb8 = Image<[u8; 3]>;  pub type Rgba = Image<[f32; 4]>;  pub type Mask = Image<bool>;
  ```

  A one-channel image is `Image<f32>`, not `Image<[f32; 1]>`, so `resized` needs a second form for it, or a small trait `Samples` for both.

  A real call site, P/panorama_seams.rs:174 to 185:

  ```rust
  // before
  let image = warped::read_colors(&warped::file(folder, name, ""), &colors)?;
  let (values, width, height) = downscale_with(
      image.values.as_flattened(), image.width, image.height, 3, factor, Filter::Lanczos3,
  );
  let image = Raster::new(width, height, values.as_chunks::<3>().0.to_vec());
  // after
  let image = warped::read_colors(&warped::file(folder, name, ""), &colors)?
      .downscaled(factor, Filter::Lanczos3);
  ```
- **Saves:** 14 declarations with their comments, about 100 lines; about 24 repacking literals at about 4 lines, about 95; flattening and copying back at 6 places, about 45; row loops, about 35; size checks, about 15. Added: methods that `Raster` does not have yet, about 40. Net **about 250** (likely range 180 to 300). It also removes one full copy of the image per resize if `resized` writes pixels directly.
- **For a C API:** helps most of all proposals. One opaque handle with width, height, pixel type and a pointer to the rows replaces ten. The panicking size checks (`assert_eq!`) move into one constructor that returns an error; today they are in write.rs:122, 140, 160, 218, 448, 489, 519, resize.rs:84, 109, fill.rs:11, 12, remap.rs:66, strips.rs:119, color.rs:216, map.rs:72.
- **Risks:** Numbers: none if bodies are moved, not rewritten. Do not turn sums over rows into `from_fn` (filters.rs:140, the row loops of resize.rs, `smoothed`): their order of additions is the result. `from_fn` needs the closure inlined; it is generic, so it is. Large but mechanical diff. `Image` is also a name in the crates `exr` and `image`.
- **Effort:** medium, two days with the tests; can be done type by type (first `Raster`, `Map`, `GrayImage`, then colors).
- **Verdict:** do it

### 2. One EXR writer over a pixel trait

- **Now:** write.rs has five entry points that differ in the pixel only: `write_exr_channel` :115, `write_exr_labels` :135, `write_exr_rgb` :153, `write_exr_rgba` :174, `write_exr_pixels` :209 (about 125 lines with comments). Behind them two ways to feed the file: planar copies (`FlatSamples`) for the first three, a line source with empty placeholder channels for the others. The code that turns a row into bytes is in write.rs:230 and again in strips.rs:205; that which makes a compressed block in write.rs:389 and strips.rs:183.
  For 8 bits, `write_rgb8` :443 repeats the JPEG branch of `write_plain` :526, takes floats only, and so four callers divide bytes by 255 to have them multiplied again: P/panorama_init.rs:252, P/checkerboard_detection.rs:100, P/keyframe_selection.rs:361, plugins/scene-preview/src/program.rs:176. `write_png_gray` map.rs:67 is a third writer.
- **Proposal:**

  ```rust
  /// What an EXR file calls the values of a pixel. Sealed.
  pub trait ExrPixel: Copy + Sync {
      type Sample: Copy;                     // f32 or u32
      const CHANNELS: &'static [&'static str];   // ["Y"], ["R", "G", "B"], ["R", "G", "B", "A"]
      fn sample(&self, channel: usize) -> Self::Sample;
  }
  // for f32, u32, [f32; 3], [f32; 4]

  #[derive(Default)]
  pub struct ExrOptions<'a> { pub storage: Storage, pub attributes: &'a Attributes, pub windows: Option<Windows>, pub packing: Packing, pub pixel_aspect_ratio: f32 }

  pub fn write_exr<P: ExrPixel>(path: &Path, image: &Image<P>, options: &ExrOptions) -> Result<(), Error>;
  pub fn write_bytes<P: BytePixel>(path: &Path, image: &Image<P>, jpeg_quality: u8) -> Result<(), Error>; // u8, [u8; 3]
  ```

  The private `Look` (write.rs:189) already is most of `ExrOptions`. Before and after, P/ldr_to_hdr_merge.rs:370:

  ```rust
  write_exr_rgb(&path, images.size, mask.as_flattened(), storage, &attributes)?;
  write_exr(&path, mask, &ExrOptions { storage, attributes: &attributes, ..Default::default() })?;
  ```
- **Saves:** about 85 of the 125 lines of entry points, 35 of shared row and block code, 40 of the 8-bit writers, 20 at the four callers; added about 50. Net **about 130**, fairly sure.
- **For a C API:** helps: one `write(image, options)`.
- **Risks:** The planar path and the line path must give the same file. Both go through `write_blocks`, but this has to be checked by comparing files byte by byte for each kind before the planar one is dropped. The line path is also the faster one (docs/agents/images.md), so one-channel and RGB files should get quicker. Bytes to floats and back give the same byte for all 256 values (tried in the sketch), so previews do not change.
- **Effort:** medium, a day. Needs 1.
- **Verdict:** do it

### 3. One way to write a file whole

- **Now:** "Write under another name, then rename" is written **nine** times, with seven ways to name the temporary file:

  | Place | Name | Cleans up after an error |
  |---|---|---|
  | av-matching/src/file.rs:9 | `stem.PID.tmp` | yes |
  | av-features/src/regions.rs:174 | `stem.PID-COUNT.ext` | yes |
  | av-sfmdata/src/io.rs:115 | `name.PID-NANOS.tmp` | yes |
  | av-image/src/write.rs:325, 354 | `stem.PID.exr` | yes |
  | av-image/src/write.rs:521, 574 | `stem.PID.ext` | yes |
  | av-image/src/strips.rs:96, 132 | `stem.PID.exr` | only through `finish` |
  | P/relative_pose_estimating.rs:212 | `stem.PID.tmp` | no |
  | av-telemetry/src/statistics.rs:176 | `name.writing.PID` | no |
  | meshroom-core/src/compute.rs:136 | `name.writing.ID` | no |

  (A tenth in the settings, meshroom/src/recent.rs:341, and downloads, meshroom-core/src/downloads.rs:250 and 391, have rules of their own.) Names with the process number alone can meet when two computers write to one shared folder.
  And many writers do not do it at all, so a program that is stopped leaves half a file under the final name: `write_rgb8` write.rs:460, `write_png_gray` map.rs:75, av-hdr/src/{brackets.rs:247, curve.rs:116, sampling.rs:401}, av-calibration/src/checkerboard/file.rs:71 and color_checker/file.rs:39, av-matching/src/pairs.rs:45, the mesh formats av-mesh/src/{textured.rs:147, 190, clean.rs:378, formats/fbx.rs:488, gltf.rs:301, 308, 328, stl.rs:23, ply.rs:22}, and the user's project itself, meshroom-core/src/project.rs:64 and meshroom/src/app.rs:615.
- **Proposal:** in `av-core` (or `av-system`), below all others:

  ```rust
  /// A file that gets its name only when `finish` is called. Dropped before that, it is removed.
  pub struct Unfinished { path: PathBuf, temporary: PathBuf, kept: bool }
  impl Unfinished {
      pub fn new(path: &Path) -> Self;       // keeps the extension: some encoders go by it
      pub fn path(&self) -> &Path;
      pub fn finish(self) -> io::Result<()>;
  }
  pub fn write_whole<E: From<io::Error>>(path: &Path, write: impl FnOnce(&Path) -> Result<(), E>) -> Result<(), E>;
  pub fn write_whole_with(path: &Path, write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> io::Result<()>;
  ```

  Before and after, av-hdr/src/curve.rs:116: `std::fs::write(path, text)` becomes `av_core::write_whole(path, |file| std::fs::write(file, &text))`. In strips.rs the thread's struct holds an `Unfinished`, which also removes the file of a writer that is dropped halfway (today it stays: `StripWriter` has no `Drop`).
- **Saves:** about 115 lines of the nine, plus 45 for one tested module; net **about 70**. The better reason is that the 17 or so writers above become safe with one line each.
- **For a C API:** helps: a caller never sees half a file, also when it cancels.
- **Risks:** Upstream reads every file whose name contains `matches.txt` (file.rs:7), so the temporary name must not contain the full old name; `stem.PID-COUNT.ext` contains `matches` but for `0.matches.txt` gives `0.matches.PID-0.txt`, which is fine. A folder watched for `*.exr` sees the temporary file, as today. On Windows a rename over an open file fails; compute.rs:140 works around it, which belongs into the shared code. For an OBJ with its MTL and textures only each file is whole, not the set.
- **Effort:** small for the nine, small again for the others.
- **Verdict:** do it

### 4. One function for taking a lens's distortion out

- **Now:** The same loop, "for each pixel of the target, where in the source is it; if inside, sample there", four times: av-imageproc/src/lib.rs:277 (15 lines), P/export_images.rs:228 (30), P/export_animated_camera.rs:203 (34), P/export_distortion.rs:442 (12 of `undistort_image`). They differ in the fill (opaque or transparent black), an offset of the window and a correction. `camera_to_image(add_distortion(image_to_camera(p)))` itself is there four times: lib.rs:282, export_images.rs:246, export_animated_camera.rs:141, export_distortion.rs:405; its opposite `undistorted_pixel` is a method of `Intrinsic`. The map for compositing programs is written twice: export_animated_camera.rs:375 and export_distortion.rs:411.
- **Proposal:** `Intrinsic::distorted_pixel` in `av-camera`, next to `undistorted_pixel`, and in av-image/src/remap.rs:

  ```rust
  /// Each pixel is what the source shows at `place`, sampled bilinearly, or `fill` outside.
  pub fn sample_by(source: &Image<[f32; 4]>, size: (usize, usize), fill: [f32; 4],
                   place: impl Fn(usize, usize) -> Vector2<f64> + Sync) -> Image<[f32; 4]>;
  ```

  ```rust
  // before: av-imageproc/src/lib.rs:277 to 291, 15 lines. After:
  fn undistort(image: &Rgba, camera: &Intrinsic) -> Rgba {
      sample_by(image, image.size(), [0.0, 0.0, 0.0, 1.0], |x, y| {
          camera.distorted_pixel(Vector2::new(x as f64, y as f64))
      })
  }
  ```

  (`av-image` has no `nalgebra` type in `remap_by`, which takes `[f64; 2]`; the same can be used here.)
- **Saves:** about 90 lines for the four and 20 for the second map; added about 40. Net **about 70**, sure.
- **For a C API:** helps: undistorting an image is one of the first things a caller wants, and today three of the four are in programs.
- **Risks:** `sample_linear` takes `f32` and `contains` `f64`: keep both conversions as they are. It must not become a case of `remap_by`, which averages where the map shrinks the image: upstream does so in one program and not in these. The two `region_of_definition` (export_images.rs:146 cuts, export_animated_camera.rs:160 rounds and uses the principal point) differ on purpose and stay.
- **Effort:** small. Better after 1.
- **Verdict:** do it

### 5. Constructors for scene records

- **Now:** The records of `av-sfmdata` are written out in full wherever one is made, mostly with the same values:
  - `CameraPose { pose, locked: false, rotation_only: false, removable: true, uncertainty: [0.0; 6] }`, 11 times: av-sfmdata/src/abc/external.rs:189, gt.rs:199, av-sfm/src/{smoothness.rs:371, bootstrap.rs:256, nodal.rs:59, expand.rs:391, panorama.rs:320}, meshroom-core/src/process.rs:932, P/{import_e57.rs:225, panorama_init.rs:275}, and P/sfm_pose_injecting.rs:167 with other flags. `nodal.rs` and `panorama.rs` even have the same function `turned`.
  - `View` with all but two or three fields empty, 4 times: av-ingest/src/views.rs:87, av-sfmdata/src/{gt.rs:174, abc/external.rs:200}, P/import_e57.rs:233.
  - `Landmark` with `locked: false, color: [255; 3]`, 9 times: av-sfm/src/{bootstrap.rs:227, 280, 472, nodal.rs:86, triangulation.rs:177, 316, 345, panorama.rs:486}, P/{import_e57.rs:261, meshing.rs:323}.
  - The not yet known `SubPose`, 6 times: abc/read.rs:395, 523, usd/read.rs:201, av-ingest/src/views.rs:261, av-keyframe/src/selection.rs:799, av-sfm/src/transfer.rs:92.
- **Proposal:**

  ```rust
  impl From<Pose> for CameraPose { /* free, removable, uncertainty unknown */ }
  impl View { pub fn new(id: IndexT, image: ImageInfo) -> Self }           // everything else unknown
  impl Default for SubPose { /* uninitialized */ }
  impl Landmark { pub fn new(describer: DescriberType, position: Vector3<f64>, observations: BTreeMap<IndexT, Observation>) -> Self }
  ```

  ```rust
  // before, av-sfm/src/expand.rs:389 to 398
  sfm.poses.insert(pose, CameraPose { pose: resection.pose, locked: false, rotation_only: false, removable: true, uncertainty: [0.0; 6] });
  // after
  sfm.poses.insert(pose, resection.pose.into());
  ```

  `Landmark { parallax_robust: true, ..Landmark::new(..) }` keeps the exception visible.
- **Saves:** poses about 60, views about 32, sub-poses about 18, landmarks about 25; added about 45. Net **about 90**, sure.
- **For a C API:** helps: new fields stop breaking all callers, and the API needs these constructors anyway.
- **Risks:** The readers of the formats must keep writing every field: their defaults differ on purpose (see 14), and a forgotten field should not compile there. `removable` is the trap: `true` here, but `false` in JSON (json/read.rs:380).
- **Effort:** small, half a day.
- **Verdict:** do it

### 6. Alembic: one typed constructor instead of 13

- **Now:** av-alembic/src/values.rs:134 to 246: `u32_scalar`, `u16_scalar`, `i8_scalar`, `f64_scalar`, `bool_scalar`, `string_scalar`, `u32_array`, `u64_array`, `f32_array`, `f64_array`, `f64_vectors`, `bool_array`, `string_array`, 113 lines that differ in a type name. `Sample::from_bytes(x.iter().flat_map(|v| v.to_le_bytes()).collect())` 6 more times: schema.rs:107, 248, 293, 302, 324, av-sfmdata/src/abc/write.rs:650. `Body::Scalar` and `Body::Array` (model.rs:250) have the same three fields, so 7 places match both to do one thing (model.rs:282 to 314, 333 to 354, 438 to 468, values.rs:125, read.rs:236, write.rs:104). `write_header` write.rs:212 has 10 parameters, one of them unused (`_reserved`), called as `(header, property, None, 0, 0, 0, 0, 0, false, false)`.
- **Proposal:**

  ```rust
  /// A value Alembic can hold. Implemented by a macro of 4 lines for numbers, by hand for bool.
  pub trait Element: Copy { const POD: Pod; fn put(self, out: &mut Vec<u8>); }
  impl Sample { pub fn of<T: Element>(values: &[T]) -> Self; }
  impl Property {
      pub fn value<T: Element>(name: &str, value: T) -> Self;
      pub fn list<T: Element>(name: &str, values: &[T]) -> Self;
      pub fn text(name: &str, value: &str) -> Self;
      pub fn texts<S: AsRef<str>>(name: &str, values: &[S]) -> Self;
  }
  pub enum Body { Compound(Vec<Property>), Values { array: bool, data_type: DataType, time_sampling: u32, samples: Vec<Arc<Sample>> } }
  #[derive(Default)] struct Header { typed: Option<(DataType, bool)>, time_sampling: u32, samples: u32, first: u32, last: u32, scalar_like: bool, homogeneous: bool }
  ```

  `Property::u32_scalar("mvg_viewId", id)` becomes `Property::value("mvg_viewId", id)`: the width in the file then follows from the variable, so where it matters one writes `Property::value::<u32>(..)`.
- **Saves:** constructors about 65, samples about 12, `Body` about 40, header about 8. Net **about 120**, sure.
- **For a C API:** neutral, an inner layer.
- **Risks:** The type in the file now follows from inference; the roughly 65 call sites need a look once, and a test that writes a scene and compares its bytes before and after. No numbers are computed.
- **Effort:** small, half a day.
- **Verdict:** do it

### 7. Alembic scene reader: typed properties, no dead `parts`

- **Now:** av-sfmdata/src/abc/read.rs (859 lines). `Props` :31 has seven getters with a `frame` that is passed 41 times; most calls are `props.bool("...", frame).unwrap_or(false)`, broken over three lines by the formatter. `.parse().map_err(|e: av_core::UnknownName| invalid(e.to_string()))` stands 6 times (:145, 149, 155, 194, 198, 424). `Importer::parts` is always `Parts::ALL` (:854), so about 15 conditions on it never matter (:291, 350, 366 to 386, 389, 420, 503, 636, 769 to 790). `external.rs:82` `pose_of` is `pose_from` :78 with a flip on both sides, in the same order of operations. Elsewhere in the crate: usd/read.rs:240 and 252 `distortion` and `undistortion` differ in the type only, and the constant for the format's version is in json/mod.rs:16 and abc/mod.rs:23.
- **Proposal:**

  ```rust
  struct Props<'a> { compound: Option<&'a Property>, frame: usize }
  trait Stored: Sized { fn read(property: &Property, frame: usize) -> Option<Self>; }   // u32, bool, f64, String, Vec<..>
  impl Props<'_> {
      fn get<T: Stored>(&self, name: &str) -> Option<T>;
      fn or<T: Stored>(&self, name: &str, default: T) -> T;
      fn named<T: FromStr<Err = UnknownName>>(&self, name: &str, default: &str) -> Result<T, Error>;
  }
  ```

  ```rust
  // before, read.rs:217
  camera.ratio_locked = props
      .bool("mvg_intrinsicPixelRatioLocked", frame)
      .unwrap_or(true);
  // after
  camera.ratio_locked = props.or("mvg_intrinsicPixelRatioLocked", true);
  ```

  The same with `Error: From<UnknownName>` serves json/read.rs:94 to 114. usd/read.rs already has this form (`or(&prim, name, default)`, `attribute::<T>`), so the three readers would read alike.
- **Saves:** property calls about 40, names about 15, `parts` about 25, pose about 17, `distortion` about 11, others 5; added about 15. Net **about 100**, fairly sure.
- **For a C API:** neutral. If loading only a part of a scene is wanted later, `load(path, parts)` should do it for all formats, after reading, not in one reader.
- **Risks:** Defaults must be copied exactly. `external.rs` and `read.rs` compute `(flip * m * flip)^-1` in the same order, but build the flip separately: compare the numbers once.
- **Effort:** small to medium, a day.
- **Verdict:** do it

### 8. Algorithms and settings that sit in programs

- **Now:** Library work that a C API could not reach, all in `plugins/alicevision`:
  - Images: `StorageType` with `prepare`, `packing`, `header` (P/storage.rs, 132 lines: decides how a file is stored and which metadata survive); `erode` P/mask_eroding.rs:53 (32 lines) and joining masks P/mask_processing.rs:77; the target windows and transforms of P/export_images.rs:146 to 259 (114 lines) and P/export_animated_camera.rs:141 to 235 (95 lines); `resample` P/export_meshroom_maya.rs:48; `draw_flow` P/keyframe_selection.rs:237.
  - HDR: `Groups` with `exposures` and `read_images` P/hdr.rs:164 to 294 (130 lines), `Method` :132, and the whole of `write_merged` P/ldr_to_hdr_merge.rs:296: merging a bracket is spread over the program, `av-hdr` has the steps only.
  - Panorama: `turned` P/panorama_prepare_images.rs:63 (a second `filters::reorient`), `Place` P/warped.rs:22, the scaling and mask reading of P/panorama_seams.rs:134 to 160.
  - `av-panorama::compose::Images` (a trait with reading behind it) and `av-imageproc::Steps` (options in a struct, `outcome` and `process`) show the form the rest should have.
- **Proposal:** Move each to its crate when it is touched, options as a struct with `Default`, no `ArgMatches`, `anyhow` or `Path` output naming in it:

  ```rust
  // av-hdr
  pub struct Brackets { .. }                       // was P/hdr.rs `Groups`
  impl Brackets { pub fn new(scene: SfmData, size: usize) -> Result<Self, Error>; }
  pub fn merge_bracket(images: &[Rgb], exposures: &[f64], response: &Curve, options: &MergeOptions) -> Result<Merged, Error>;
  // av-image
  impl Mask { pub fn eroded(&self, radius: usize) -> Mask }
  ```

  First and cheapest: `StorageType` to `av-image`. Then `write_image(..., storage: impl FnOnce(&mut [f32]) -> Storage, ...)` (output.rs:41), a closure only because the crate does not know the type, becomes a field of `Output`: `let storage = |values: &mut [f32]| settings.storage.prepare(values);` P/image_processing.rs:626 goes away. The constant for half precision's limit, twice now (P/storage.rs:15, P/export_animated_camera.rs:24), and the three loops over `["ExposureTime", "FNumber", "XResolution"]` (P/storage.rs:126, P/export_images.rs:379, P/export_animated_camera.rs:330) become one.
- **Saves:** about **30** for storage, else nothing: it moves about 550 lines.
- **For a C API:** helps, it is the condition for one.
- **Risks:** `header` of P/storage.rs also renames metadata that begin with `raw`, the two export programs do not: use only its number part for these, or their files change.
- **Effort:** small each, medium in all. Needs 1 and 4 first for the image parts.
- **Verdict:** do it, step by step

### 9. One reading loop for the video decoders

- **Now:** av-video/src/foundation.rs:399 to 440 and gstreamer.rs:758 to 800 have the same loop: take the early frame or the next, compare its time within a tolerance, skip, return, jump to the start if a jump went too far, or keep the frame and say it was left out. macos.rs:270 to 307 has it without the jump. The fields `early` and `jumped` are there with it. `fallback.rs` picks one of two decoders by an enum.
- **Proposal:**

  ```rust
  trait Backend {
      type Sample;                      // an associated type: no boxing, no dynamic dispatch
      const NAME: &'static str;
      const NEAR: u64;
      fn next(&mut self) -> Result<Option<(Self::Sample, i64)>, String>;
      fn jump(&mut self, time: i64) -> Result<(), String>;
      fn image(&mut self, sample: &Self::Sample) -> Result<Frame, String>;
  }
  struct Reader<B: Backend> { backend: B, early: Option<(B::Sample, i64)>, jumped: bool }
  impl<B: Backend> Reader<B> { fn read(&mut self, times: &[i64], frame: usize, wanted: bool) -> Result<Option<Frame>, String>; }
  ```
- **Saves:** two loops of about 40 and one of 30, against about 45 for the trait and loop and 25 for the glue. Net **about 40**, not very sure.
- **For a C API:** neutral. Separately, `Frames<'a>` (lib.rs:125) borrows its `Video`; a C handle needs one that owns it: hold the inner part of `Video` in an `Arc`, small, and `Frames` loses its lifetime.
- **Risks:** Three systems, of which only one can be tried on this computer. GStreamer counts frames for files without times (:763), and macOS compares `CMTime` as fractions and needs an autorelease pool around the loop: these stay special. The loop can be unit tested with a made-up backend, which the three cannot be today.
- **Effort:** small to write, medium with tests on three systems.
- **Verdict:** worth trying, when one of the decoders is changed anyway; the owned `Frames` when the API comes

### 10. A type for color spaces, one place for headers

- **Now:** Color spaces are `&str` compared without case: color.rs:270 to 330, rgba.rs:42 to 47, output.rs:49 to 61, linear.rs:66 and 179, P/hdr.rs:230, P/ldr_to_hdr_merge.rs:256. `"linear"`, `"srgb"`, `"sRGB"` and `"no_conversion"` have a meaning, any other name goes to the configuration. `convert_packed` color.rs:270 has 8 parameters. The attribute `"AliceVision:ColorSpace"` is put into a map by hand in 10 places (av-image/src/output.rs:85, av-mesh/src/texturing.rs:823, P/{export_distortion.rs:438, ldr_to_hdr_merge.rs:284, 349, 359, keyframe_selection.rs:333, panorama_warping.rs:143, export_images.rs:300, export_animated_camera.rs:273, panorama_post_processing.rs:117}). `Attribute::Doubles(Vec<f64>)` panics unless it has 3, 9 or 16 numbers (write.rs:290).
- **Proposal:** `enum ColorSpace { Linear, Srgb, AsStored, Named(String) }` with `FromStr` and `Display`; `ColorConfig::convert(&self, image: &mut Image<[f32; N]>, from: &ColorSpace, to: &ColorSpace)` with the path added to the error by the caller; and a type instead of the bare map:

  ```rust
  pub struct Attributes(BTreeMap<String, Attribute>);
  impl Attributes {
      pub fn of(metadata: &Metadata) -> Self;                 // was exr_attributes
      pub fn set(&mut self, name: &str, value: impl Into<Attribute>) -> &mut Self;   // &str, i32, f32, Vector3, Matrix3, Matrix4
      pub fn color_space(&mut self, space: &ColorSpace) -> &mut Self;
  }
  ```

  ```rust
  // before, P/panorama_warping.rs:138 to 145, 8 lines; after
  attributes.set("AliceVision:tileSize", TILE as i32).color_space(space);
  ```
- **Saves:** about 55, added about 25. Net **about 30 to 40**.
- **For a C API:** helps a little: an enum and a name instead of magic strings, and no panic.
- **Risks:** The case in which a name is written to the file must stay (`linear`, `sRGB` or `srgb` by place).
- **Effort:** small to medium.
- **Verdict:** worth trying, together with 2

### 11. Decoded pixels: use what exists

- **Now:** linear.rs:172 to 196 (`read_srgb`) divides by alpha, converts and multiplies again, as `ColorConfig::convert_visible` color.rs:241 does with the same arithmetic; `to_srgb` color.rs:193 exists for it alone. Four functions turn a decoded file into pixels with regard to alpha: `rgb_bytes` pixels.rs:95, the mask pixels.rs:159, `gray` with helpers pixels.rs:262, `rgba_values` rgba.rs:125.
- **Proposal:** (a) `read_srgb` calls `convert_visible`; `to_srgb` goes. (b) `gray` as `rgba_values` followed by the weights.
- **Saves:** (a) **about 25**, sure. (b) about 40.
- **For a C API:** neutral.
- **Risks:** (a) alpha is untouched by the conversion, so the divisor is the same before and after. (b) the arithmetic is the same, but it needs four times the memory for gray photos, and a file of one channel must take it directly, not weighted. `rgb_bytes` and the mask round differently and stay.
- **Effort:** small.
- **Verdict:** (a) do it; (b) not worth it, the memory matters in feature extraction

### 12. Errors: path once

- **Now:** `map_err(|source| Error::X { path: path.to_owned(), source })` about 15 times in `av-image` alone (map.rs:50, 77, 93, linear.rs:100, write.rs:350, 355, 453, 577, strips.rs:143, 232, 261, pixels.rs:234, metadata.rs), and in av-hdr/src/{brackets.rs:247, 253, curve.rs:116, 120, sampling.rs:401, 405}, av-ingest/src/{views.rs:41, features.rs:162, 168, scans.rs:41, 74}, av-panorama/src/head.rs:58. In `av-sfmdata` it is the other way round: `Error::{Usd, Ply, Alembic, GroundTruth}(String)` lose the path and the cause.
- **Proposal:** one struct per crate, `pub struct Error { path: PathBuf, kind: ErrorKind }`, with `trait At<T> { fn at(self, path: &Path) -> Result<T, Error>; }` for `Result<T, impl Into<ErrorKind>>`: `File::open(path).at(path)?`. Not one error for the workspace: the crates' kinds have little in common.
- **Saves:** about 45 in `av-image`, less elsewhere; added about 20. Net **about 40**.
- **For a C API:** helps: a kind to number and a message with the file, for every crate the same way.
- **Risks:** messages change a little (allowed); tests that match variants.
- **Effort:** small per crate.
- **Verdict:** worth trying, in `av-image` and `av-sfmdata` first

### 13. What a C API needs that no refactoring here gives

Not a saving; listed so that it is decided before the API is begun.

- **Cancellation:** none in the `av-*` crates. `av_system::progress::Progress` is already handed to the long functions (av-ingest/src/{features.rs:95, views.rs:114, scans.rs:67}, av-panorama/src/seams.rs:150), so a flag in it (`progress.is_cancelled()`, set by the caller) needs no new parameter there. Filters, merging, blending and reading of scenes get no `Progress` yet. **Verdict:** do it when the API comes; small.
- **Environment:** `ColorConfig::from_environment` (color.rs:148) is called in 30 places; the search for the configuration should be public with explicit paths. `ALICEVISION_VIDEO_DECODER` (fallback.rs:9) and GStreamer's folder (gstreamer.rs:61; gstreamer.rs:75 even sets variables of the process on Windows).
- **Threads:** The crates use whatever rayon pool is current, which is right; the pool is built in about 30 programs (`ThreadPoolBuilder`). A C API can `install` its own pool. compose.rs:423 and contact_sheet.rs:84 size their batches by `current_num_threads`, which changes memory, not results.
- **Panics on arguments:** the size checks under 1, `images[0]` of an empty list (av-hdr/src/merge.rs:43, 44), scans.rs:62 (index).
- **Closures at the surface:** `finish` and `assemble` (av-panorama/src/finish.rs:30, 241) and `compose` (a trait) suit Rust; in C each needs a function pointer with user data. Fine as they are.
- **Values that mean "unknown":** `Observation::depth` negative, `Luminance::exposure` -1 (av-hdr/src/brackets.rs:204), `Intrinsic` scale -1 (av-ingest/src/intrinsics.rs:277), `ExposureSetting` -1. Upstream's files hold them so; an `Option` in the model would have to be turned back at each format and may change a comparison. Leave.

### 14. One schema for all scene formats

- **Now:** JSON (read 521, write 331 lines), Alembic (859 + 804 + 222), USD (519 + 622), ground truth 210, PLY 236, BAF 100: each walks the same model by hand. The idea is one description of the records, `fn visit(&mut self, v: &mut impl Visitor)`, that every format implements once.
- **Proposal:** rejected after comparing them field by field, because the formats do not hold the same thing:
  - Missing values mean different things: `removable` is false in JSON, true in Alembic and USD; an undistortion is locked in JSON by default, free in the others; the sensor is 36 x 24, `[24, 36]` or the camera's own; `initializationMode` is calibrated, none or 0; `ratioLocked` is required in JSON, else true. All are upstream's.
  - The shape differs: principal point as offset (JSON, Alembic) or absolute (USD); landmarks as objects (JSON) or as columns, with observations by landmark and by view (USD, Alembic); a view is a record (JSON), a camera under a transform (Alembic), two prims (USD).
  - JSON and Alembic read old versions with rules for each (`since(n)`).
- **Saves:** perhaps 300 lines on paper, eaten by the exceptions, which would then sit in a generic layer instead of next to the field they concern.
- **For a C API:** neutral: it sees `SfmData`, not the formats.
- **Risks:** silent changes of defaults in files that others read.
- **Effort:** large.
- **Verdict:** not worth it; 5, 6 and 7 take out what is really the same

## What should stay apart

- **`Map::gaussian`** (map.rs:109), `sharpen` (filters.rs:96), `Filter::Gaussian` (resize.rs), `blur` (av-hdr/src/merge.rs:155), `smoothed` (av-panorama/src/raster.rs:96), `halve` (finish.rs:159): all smooth, but with different kernels, borders, fused or separate multiplication, order of sums and weighting by alpha. They follow OpenImageIO, OpenCV and three parts of upstream.
- **`sample_linear`** (remap.rs:16), `sample` (circle.rs:302), `interpolate` (av-mesh/src/texturing.rs:103), `Pyramid::sample`: precision and borders differ. `area_mean` is not a filter of `resize_with`.
- **`to_linear` and `to_linear_f64`**, `lab::from_rgb` and `from_bytes`: other precision, other results.
- **`rgb_bytes` and the mask** beside `rgba_values`: other rounding (see 11).
- **Pose to matrix** in usd/mod.rs:31 and abc/write.rs:19: signs by element or by matrix products, which round differently.
- **The two `region_of_definition`** (see 4) and `remap_by` beside the proposed `sample_by`.
- **`Turn` of heif.rs:239, av-video/src/turn.rs, av-panorama/src/contact_sheet.rs:11 and `filters::reorient`:** four ways to turn an image. The first follows HEIF's boxes, the second a 2x2 matrix from a video, the third samples while turning and leaves mirrored ones alone. A common type would need conversions at each end as long as the code it replaces. Only P/panorama_prepare_images.rs:63 can use `reorient` (15 lines, under 8).
- **Boxes of ISO files** in heif.rs:112, heif/libheif.rs and av-video/src/quicktime.rs:33: three readers of about 25 lines that treat broken files differently, in crates that do not know each other. About 30 lines at best.
- **`functions!`** in heif/libheif.rs and gstreamer.rs: two short macros for loading libraries with different needs.
- **`calibration::{debevec, grossberg, laguerre}`** (av-hdr): three functions `(groups, ...) -> Result<Curve, Error>` with different parameters. A trait would have three implementations and one `match` as its only user, which is the `match` of today.
- **`Integral`, `Blocks`** (av-hdr/src/sampling.rs), `Region`, `Layout`, `Chosen` (av-panorama): used once, and clear.
- **`rayon` in `feather`:** stays serial inside the parallel loop over images; no abstraction wanted.
- **The table of EXIF names** in raw/lgpl.rs and the text map of metadata: upstream's names and number formats are the interface.
- **`av-ingest::intrinsics`:** one rule after the other in upstream's order. A list of rules as closures would be longer.

## Order

3, 5, 6, 7 and 11(a) do not depend on anything and can be done one by one. 1 comes before 2, 4 and the image parts of 8. 10 goes with 2, 12 whenever a crate is open.

## Read

In full: all sources (not tests and examples) of `av-image`, `av-imageproc`, `av-video`, `av-alembic`, `av-sfmdata`, `av-ingest`, `av-hdr`, `av-panorama`. Docs: images.md, scenes.md, panorama.md, colors.md in docs/agents.
In part: the programs warped, storage, masks, mask_eroding, mask_processing (whole); hdr, ldr_to_hdr_merge, image_processing, export_images, export_animated_camera, export_distortion, keyframe_selection, panorama_seams, panorama_warping, panorama_prepare_images (the parts about images). Places in other crates were found by searching and read around the hit.

## Not covered

- Nothing was changed, built or measured in the workspace; that files stay the same after 2 and 6 is to be checked when they are made.
- Command line, thread pools and logging of the programs, `av-depthmap` and `av-features` (their images have their own sizes and layouts for good reasons), `av-mesh` formats, the GUI: only as far as the searches reached them.
- The image code of the plugins `depth`, `depth-fill` and `segmentation` was counted, not read; `Image<T>` likely fits there too.
- Tests: whether they would shrink with 1 and 5.
