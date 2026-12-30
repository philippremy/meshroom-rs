# Geometry, matching, features, structure from motion, calibration, keyframes

Part of the [analysis of abstractions](README.md), which says how the parts fit together and settles where two of them propose the same.

Crates: av-core, av-numeric, av-graph, av-robust, av-solver, av-camera, av-multiview, av-features, av-matching, av-sfm, av-calibration, av-keyframe (26,282 lines in `src`).

**In short.** These crates are in good order: no printing, no exits, one way to report progress, solvers and models separate from their users. There is no large hidden duplication; all proposals marked "do it" together save about 700 lines (under 3 %). The gain for a C API is larger than the gain in lines: an owned posed camera, one constructor for each scene part, one meaning of "the solver failed", one descriptor dispatch. The largest block that looks repetitive, the camera and distortion models (about 1,000 lines), cannot be shrunk without changing the last bits of derivatives (see 18).

Numbers are lines of `src` as they stand, `+` for new code as rustfmt would lay it out. "Exact" means counted at every place, "estimate" means the new code was sketched but not written in full. No proposal was tried on the workspace. The signatures of 2, 7, 8 and 11 were compiled in a stand-alone sketch.

## Do it

### 1. Constructors for the parts of a scene
- **Now:** all fields are written out wherever a pose, landmark or observation is made.
  - `CameraPose` with the same defaults (not locked, not rotation only, removable, no uncertainty), 11 times: `av-sfm/src/nodal.rs:58-69`, `panorama.rs:319-330` (the same function `turned` as in nodal.rs), `bootstrap.rs:255-263`, `smoothness.rs:371-380`, `expand.rs:389-398`; `av-sfmdata/src/gt.rs:197-206`, `abc/external.rs:187-196`, `abc/read.rs:511-517` (locked); `meshroom-core/src/process.rs:930-939`; `programs/import_e57.rs:223-232`, `panorama_init.rs:275-284`. A twelfth differs in two flags: `sfm_pose_injecting.rs:167-173`. 113 lines.
  - `Landmark` with defaults, 10 times: `nodal.rs:86-97`, `bootstrap.rs:227-235`, `280-289`, `472-481`, `triangulation.rs:177-185`, `316-324`, `345-354`, `panorama.rs:486`; `av-sfmdata/src/ply.rs:218-226`; `import_e57.rs:261-269`, `meshing.rs:323-331`. About 95 lines.
  - From a track's observation to the scene's: `bootstrap.rs:195-203` and `nodal.rs:71-79` (identical), `triangulation.rs:168-173`, `280-285`. 30 lines.
  - Tests spell the same out in 14 files.
- **Proposal** (`av-sfmdata`; the last one in `av-matching/src/tracks.rs`, whose type it converts):
  ```rust
  impl Pose { pub fn turned(rotation: Matrix3<f64>) -> Self }              // at the origin
  impl CameraPose { pub fn new(pose: Pose) -> Self }                       // free, removable
  impl Landmark {
      pub fn new(describer: DescriberType, position: Vector3<f64>,
                 observations: BTreeMap<IndexT, Observation>) -> Self      // white, free
  }
  impl tracks::Observation { pub fn seen(&self) -> av_sfmdata::Observation } // without the depth
  ```
  `expand.rs:389`, before:
  ```rust
  sfm.poses.insert(
      pose,
      CameraPose {
          pose: resection.pose,
          locked: false,
          rotation_only: false,
          removable: true,
          uncertainty: [0.0; 6],
      },
  );
  ```
  after:
  ```rust
  sfm.poses.insert(pose, CameraPose::new(resection.pose));
  ```
  Where one flag differs: `Landmark { parallax_robust: true, reference_view: Some(id), ..Landmark::new(..) }`.
- **Saves:** poses 80, landmarks 55, observations 20, less 40 for the new functions: about 115 in `src`, and about as much again in tests over time. Sure within 20.
- **For a C API:** helps. A C caller makes a landmark with three arguments, and a new field does not break the callers.
- **Risks:** none for numbers. The depth is dropped at three of the four conversions and kept at `triangulation.rs:280`; that difference must stay visible (`Observation { depth: o.depth, ..o.seen() }`).
- **Effort:** small.
- **Verdict:** do it.

### 2. Defaults in the robust kernels' traits
- **Now:** `av-robust/src/lib.rs:12-68` has two traits whose methods nearly all kernels answer alike. Kernels: `av-multiview/src/kernels.rs` Planar 136-208, Essential 294-351, Spherical 366-411, Rotation 426-471, Ray 499-564; `av-sfm/src/resection.rs:60-115`, `similarity.rs:84-130`, `triangulation.rs:66-100`.
  - `unnormalize` does nothing in 7 of 8 (14 lines).
  - `threshold_normalizer` is 1 in 6 of 7 (24 lines).
  - `unnormalize_error` is always the distance divided by the normaliser (28 lines, 7 times). Dividing by 1.0 is exact, so one default gives the same bits.
  - `distance` and `largest_error` are overridden together by the two kernels whose errors are not squared (`kernels.rs:557-563`, `resection.rs:108-114`, 16 lines). Overriding only one of them would be a silent mistake.
- **Proposal:**
  ```rust
  pub trait ContrarioKernel: Kernel {
      /// Whether errors are squared distances.
      const SQUARED: bool = true;
      fn log_alpha0(&self) -> f64;
      fn error_dimension(&self) -> f64;
      fn threshold_normalizer(&self) -> f64 { 1.0 }
      fn distance(&self, error: f64) -> f64 { if Self::SQUARED { error.sqrt() } else { error } }
      fn largest_error(&self, precision: f64) -> f64 { /* by SQUARED, in today's order of products */ }
      fn threshold(&self, error: f64) -> f64 { self.distance(error) / self.threshold_normalizer() }
  }
  ```
  `resection.rs:88-115`, before: 28 lines of six methods. After:
  ```rust
  impl ContrarioKernel for PoseKernel<'_> {
      const SQUARED: bool = false;

      fn log_alpha0(&self) -> f64 {
          (PI / f64::from(self.intrinsic.width * self.intrinsic.height)).log10()
      }

      fn error_dimension(&self) -> f64 {
          2.0
      }
  }
  ```
- **Saves:** 82 removed, 13 added: 69 (exact but for blank lines).
- **For a C API:** neutral; the kernels stay inside.
- **Risks:** `precision * precision * n * n` must keep its order (Planar has `n != 1`). Kernels stay generic, so nothing is dispatched at run time.
- **Effort:** small.
- **Verdict:** do it.

### 3. Placing tracks on a mesh and at depths is one loop
- **Now:** `av-sfm/src/triangulation.rs:293-331` (`place_tracks_on`) and `333-358` with `366-387` (`place_track`, `place_tracks`): 87 lines. Both try each view's candidate for the point, count what agrees and keep the best. They differ in the candidate, in the votes needed (1 or 2), in a last check of `min_observations` and in whether the reference view is noted. The views with a camera are gathered three times in the same five lines (241-245, 304-308, 378-382), and the caller chooses between two calls (`expand.rs:429-444`).
- **Proposal:**
  ```rust
  /// What gives the points of tracks a place.
  pub enum Source<'a> { Mesh(&'a RayMesh), Depths }
  type Seen<'a> = (IndexT, &'a Camera<'a>, &'a tracks::Observation);

  fn seen<'a>(track: &'a StoredTrack, cameras: &'a Cameras) -> Vec<Seen<'a>>;
  pub fn place_tracks(source: Source, options: &Options, cameras: &Cameras,
                      tracks: &StoredTracks, numbers: &[usize]) -> Vec<(usize, Landmark)>;
  ```
  `expand.rs:429`, before: a `match` with two calls of five and six lines. After:
  ```rust
  let source = self.mesh.map_or(Source::Depths, Source::Mesh);
  let placed = match self.options.depths {
      Depths::Ignored => Vec::new(),
      _ => place_tracks(source, &self.options.triangulation, &cameras, self.tracks.all, &numbers),
  };
  ```
- **Saves:** about 100 become 58: 40 (estimate).
- **For a C API:** helps a little: one function instead of two.
- **Risks:** ties are settled by "more than the best so far", in the order of the track's views; keep both. One view is enough on a mesh, not at a depth.
- **Effort:** small.
- **Verdict:** do it.

### 4. One writer for tracks files, and one join of tracks with features
- **Now:** `av-matching/src/tracks.rs:141-187` and `189-221` write the same JSON by hand, once from `Track` with features and once from `StoredTracks`, with `number_to` 223-226: 82 lines. `programs/sfm_triangulation.rs:127-155` joins tracks with features a second time (29 lines), in a program, where a C API cannot reach it.
- **Proposal:** the types that are read also say how they are written, and the join is a method:
  ```rust
  #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
  pub struct Observation { /* fields and renames as now */ }

  impl Track {
      /// With where its features are. The error names the feature that is missing.
      pub fn located(&self, features: &Features) -> io::Result<StoredTrack>;
  }
  /// One track at a time, so that the text is never in memory as a whole.
  fn write_list(out: &mut impl Write, tracks: impl Iterator<Item = io::Result<(usize, StoredTrack)>>) -> io::Result<()>;
  ```
  `save`, before: `write_to` with 41 lines. After:
  ```rust
  pub fn save(tracks: &[Track], features: &Features, path: &Path) -> io::Result<()> {
      let located = tracks.iter().enumerate().map(|(n, t)| Ok((n, t.located(features)?)));
      crate::file::replace(path, |out| write_list(out, located))
  }
  ```
- **Saves:** 82 + 29 become about 58: 53 (estimate). `write_list` should take `Cow` or references for stored tracks, not copy them.
- **For a C API:** helps: the join is needed there.
- **Risks:** the bytes must stay the same. `serde_json` writes numbers with the same code as now, in the order of the fields (`featureId`, `coords`, `scale`, `depth`); a unit test should compare with the present text. The program can set the scale to 0 after the join. It returns `None` on a missing feature today and has its own message.
- **Effort:** small.
- **Verdict:** do it.

### 5. A posed camera, and the views that have one
- **Now:** `SfmData::camera` gives a pair `(&Intrinsic, Pose)` for a `View`. What is built on it is made again in each file:
  - the views with a camera: `triangulation.rs:40-55` (`Camera`, `cameras`), `align.rs:40-46`, `nodal.rs:100-107`, `local.rs:82-87`, `known_poses.rs:29-42`; the same as a filter in `expand.rs:141-144`, `212-217`, `228-232`, `360-364`, `463-467`;
  - from a view's id: `align.rs:48-52`, `known_poses.rs:36-42`, `panorama.rs:475-478`, `nodal.rs:226`, `bootstrap.rs:270`, `programs/meshing.rs:334`;
  - to the world: `pose.rotation.transpose() * ...` at `panorama.rs:478`, `nodal.rs:239`, `filters.rs:63-64`, `triangulation.rs:263-264`, `341-342`;
  - `[R | t]`: `triangulation.rs:135-142` and `av-multiview/src/absolute.rs:157-162`; and back: `resection.rs:152-156`;
  - `PointFeature` to `Vector2`: `geometry/mod.rs:108`, `210`, `211`, `growing.rs:47-50`, `known_poses.rs:82`, `panorama.rs:98`;
  - in front of the camera: `nodal.rs:51-54`, `filters.rs:32-35`.
- **Proposal** (`av-sfmdata`):
  ```rust
  /// A camera and where it is.
  pub struct Camera<'a> { pub intrinsic: &'a Intrinsic, pub pose: Pose }
  impl Camera<'_> {
      pub fn project(&self, point: Vector3<f64>) -> Vector2<f64>;   // intrinsic.project(pose.to_camera(point))
      /// Positive if a point of its frame is ahead of it, where it saw it.
      pub fn ahead(&self, point: Vector3<f64>, observed: Vector2<f64>) -> f64;
  }
  impl SfmData {
      pub fn camera_of(&self, view: IndexT) -> Option<Camera<'_>>;
      pub fn cameras(&self) -> impl Iterator<Item = (IndexT, Camera<'_>)>;
  }
  impl Pose { pub fn matrix(&self) -> Matrix3x4<f64>; pub fn to_world(&self, direction: Vector3<f64>) -> Vector3<f64>; }
  impl PointFeature { pub fn position(&self) -> Vector2<f64>; }     // av-features
  ```
  `known_poses.rs:36`, before:
  ```rust
  fn camera(sfm: &SfmData, view: IndexT) -> Result<(&Intrinsic, Pose), Error> {
      sfm.views
          .get(&view)
          .and_then(|v| sfm.camera(v))
          .filter(|(c, _)| matches!(c.projection, av_camera::Projection::Pinhole))
          .ok_or(Error::NotPinhole(view))
  }
  ```
  after:
  ```rust
  fn camera(sfm: &SfmData, view: IndexT) -> Result<Camera<'_>, Error> {
      let camera = sfm.camera_of(view).ok_or(Error::NotPinhole(view))?;
      (camera.intrinsic.projection == Projection::Pinhole).then_some(camera).ok_or(Error::NotPinhole(view))
  }
  ```
- **Saves:** about 100 removed, 50 added: 50 (estimate). Most callers of `sfm.camera(view)` outside these crates can stay as they are.
- **For a C API:** helps most of all here. "The camera of view 17" becomes one call, which C can have as an owned copy (intrinsic cloned, pose by value).
- **Risks:** `nodal.rs` tests `> 0.0` and `filters.rs` `< 0.0`: they differ for a point in the camera's plane and for NaN. Hence `ahead` gives the number, not a verdict. `panorama.rs:352-357` asks for a pose without an intrinsic, `panorama.rs:219` needs the pose's id: not the same question. `to_world` must multiply in the order written now.
- **Effort:** medium, for the many small places.
- **Verdict:** do it.

### 6. Lens files read by a table of names
- **Now:** `av-calibration/src/apply.rs:201-316` writes the 26 parameters of 3DEqualizer's three models three times each: as fields, in a destructuring pattern and in a `vec!`. 116 lines whose order of names must agree.
- **Proposal:**
  ```rust
  /// Each model's name in a file, and its parameters in the order the model has them.
  const MODELS: [(&str, UndistortionKind, &[&str]); 3] = [
      ("radial4", UndistortionKind::Radial4, &["distortionDegree2", "uDegree2", /* ... */]), /* ... */
  ];
  /// These are angles, in degrees.
  const ANGLES: [&str; 2] = ["lensRotation", "phiCylindricDirection"];

  #[derive(Clone, Debug)]
  struct Model { kind: UndistortionKind, params: Vec<f64> }
  impl<'de> Deserialize<'de> for Model { /* from a map: looks the name up, takes its parameters */ }
  ```
  `apply_lens`, before: `let (kind, params) = lens.model.parameters();` with the 75 line `match` behind it. After: `let Model { kind, params } = lens.model.clone();`.
- **Saves:** 116 become about 62: 54 (estimate; rustfmt puts names longer than ten letters on lines of their own).
- **For a C API:** helps slightly: the table also answers "what are the parameters called".
- **Risks:** a missing or wrong parameter must still be named in the error.
- **Effort:** small.
- **Verdict:** do it.

### 7. The two trees of the maximum flow
- **Now:** `av-graph/src/max_flow.rs` treats the source's and the sink's tree in separate code that differs only in which arc of a pair is looked at and in a sign: growing 173-201 and 202-231, the bottleneck 252-261 and 262-271, pushing 276-295 and 297-316, "is the arc open" 330-333 and 393-396. 128 of 411 lines.
- **Proposal:** `const SINK: bool` as a generic parameter, so that each tree still gets code of its own:
  ```rust
  /// The node where the tree of `i` meets the other one, if it does.
  fn grow<const SINK: bool>(&mut self, i: usize) -> Option<usize>;
  fn bottleneck<const SINK: bool>(&self, i: usize, least: f32) -> f32;
  fn push<const SINK: bool>(&mut self, i: usize, flow: f32);
  ```
  `augment`, before: 60 lines with four loops. After:
  ```rust
  let least = self.bottleneck::<false>(from, self.residual[middle]);
  let flow = self.bottleneck::<true>(to, least);
  self.residual[middle ^ 1] += flow;
  self.residual[middle] -= flow;
  self.push::<false>(from, flow);
  self.push::<true>(to, flow);
  flow
  ```
- **Saves:** 128 become about 76: 52 (estimate).
- **For a C API:** neutral.
- **Risks:** the cut depends on the order of nodes and of orphans; the loops keep it. `f32` operations are the same ones: `t += f` for the sink, `t -= f` for the source. It is hot in meshing, so measure once before and after.
- **Effort:** small.
- **Verdict:** do it. The gain is that a fix cannot miss one of the two.

### 8. Cascade hashing as one more index
- **Now:** `av-matching/src/photometric.rs:153-190` and `191-212` are the same loop over groups, queries, ratio test, cross check and progress, once for cascade hashing and once for `Index` (`279-302`), which has the exact search and the forest. 60 lines and 24.
- **Proposal:** a third variant:
  ```rust
  enum Index<'a, T: Element> {
      Exact(Exact<'a, T>),
      Forest(KdForest<'a, T>),
      Cascade { database: &'a [[T; 128]], mean: [f32; 128], hashed: Hashed, hasher: &'a Hasher },
  }
  ```
  Call site, before: the 38 lines of the arm `Method::CascadeHashingL2`. After: that arm is gone, `Index::new(options, hasher.as_ref(), *first, database)` in the other one, with `let hasher = (options.method == Method::CascadeHashingL2).then(|| hasher(options));` before it.
- **Saves:** 38 removed, 17 added: 21 (exact within 4).
- **For a C API:** helps if the search is offered by itself: one handle for every method.
- **Risks:** cross checking is skipped for "no queries" in one arm and for "no matches" in the other; the result is the same, since checking an empty list leaves it empty. The hashing of the queries stays inside `search`.
- **Effort:** small.
- **Verdict:** do it.

### 9. A failed solver is an error, and a pose that cannot fail has none
- **Now:** `bundle::adjust` returns `Ok` with a summary that says "failed" (`av-sfm/src/bundle.rs:1189-1191`), and every caller has to know: `nodal.rs:322-324`, `expand.rs:482-484`, `panorama.rs:436-438`, each with an error variant of its own for it (`nodal::Error::Adjustment`, `expand::Error::Solver`, `panorama::Error::Adjustment`). The same comparison is in `rotation_averaging.rs:192`, `geometry/refine.rs:79`, `calibration/undistortion.rs:115`, `lens/mod.rs:339`, `bundle.rs:1274` and `av-hdr`'s `laguerre.rs:119`. The root mean square error is worked out twice (`nodal.rs:326`, `panorama.rs:439`). On the other hand `refine_pose` (`bundle.rs:1247-1276`) has a `Result` that is never an error, which runs through `resection::resect`, `Expansion::resect` and `add_group` (two passes over the results at `expand.rs:365-372`) and `bootstrap::add_second`.
- **Proposal:**
  ```rust
  // av-solver
  impl Summary {
      /// The summary, or why there is no solution.
      pub fn usable(self) -> Result<Self, Failed>;          // struct Failed(&'static str): Error
      pub fn rms(&self, cost: f64) -> f64;                  // (cost / residuals.max(1)).sqrt()
  }
  // av-sfm
  pub fn adjust(..) -> Result<Summary, bundle::Error>;      // bundle::Error::Solver(#[from] Failed)
  pub fn refine_pose(..) -> Option<Pose>;
  pub fn resect(..) -> Option<Resection>;
  ```
  `expand.rs:365`, before:
  ```rust
  let found = unposed
      .par_iter()
      .map(|&view| Ok((view, self.resect(sfm, view)?)))
      .collect::<Result<Vec<_>, bundle::Error>>()?;
  let found: Vec<(IndexT, Resection)> = found
      .into_iter()
      .filter_map(|(view, resection)| Some((view, resection?)))
      .collect();
  ```
  after:
  ```rust
  let found: Vec<(IndexT, Resection)> = unposed
      .par_iter()
      .filter_map(|&view| Some((view, self.resect(sfm, view)?)))
      .collect();
  ```
- **Saves:** about 40 removed, 16 added: 24 (estimate).
- **For a C API:** helps: one place to turn into an error code, and no result that is good in type and bad in content.
- **Risks:** messages change a little (`panorama` names the step that failed: keep it with a log line). `resect` takes a view whose solver failed as not posed, as now.
- **Effort:** small.
- **Verdict:** do it.

### 10. One way to replace a file, one `%g`
- **Now:** "write under another name, then rename" is in `av-matching/src/file.rs` (24 lines), `av-features/src/regions.rs:173-201` (29), `av-sfmdata/src/io.rs:114-130` (17), and in `programs/relative_pose_estimating.rs:209-217`; outside this part in `av-telemetry/src/statistics.rs:176-179`, `meshroom-core/src/compute.rs:141-145` and three times in `av-image` (`write.rs:355`, `574`, `strips.rs:140`). Each names the temporary file differently. Three writers do without and can leave half a file: `av-matching/src/pairs.rs:44-48`, `checkerboard/file.rs:71`, `color_checker/file.rs:39`. `regions.rs:203-232` (`push_general`, 30 lines) is `av_core::format_g(value.into(), 6)`: the digits of an `f32` made an `f64` are the same, and both write `nan`, `inf` and `-0`.
- **Proposal** (`av-core`, the lowest crate all of them have):
  ```rust
  /// Gives `write` another path in the same folder, and renames it if that went well.
  pub fn replace_with<E: From<io::Error>>(path: &Path, write: impl FnOnce(&Path) -> Result<(), E>) -> Result<(), E>;
  /// The same for a stream.
  pub fn replace(path: &Path, write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> io::Result<()>;
  ```
  `relative_pose_estimating.rs:209`, before:
  ```rust
  let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
  let mut data = Vec::new();
  relative_pose::write(&mut data, &poses)?;
  fs::write(&temporary, data)
      .and_then(|()| fs::rename(&temporary, &path))
      .with_context(|| format!("cannot write '{}'", path.display()))?;
  ```
  after:
  ```rust
  av_core::replace(&path, |out| relative_pose::write(out, &poses))
      .with_context(|| format!("cannot write '{}'", path.display()))?;
  ```
- **Saves:** in this part 70 + 30 + 4 removed, 38 added: 66; more with `av-image` and the interface.
- **For a C API:** neutral, but its writers get the same promise.
- **Risks:** the name must not contain `matches.txt` whole (upstream reads every file whose name does), and should keep the extension, which some writers go by. `regions.rs`'s scheme, `stem.pid-count.ext`, does both. `sfmdata`'s error carries the path, so it wraps the plain one.
- **Effort:** small.
- **Verdict:** do it.

### 11. Descriptors by element type
- **Now:** `Descriptors` is an enum of bytes and floats, which is right for a C API. The way from it to generic code is written each time: `photometric.rs:66-107` (three `match`es and two closures), `geometry/guided.rs:51-60`, `sift/mod.rs:182-214` (`Stored::collect`), `regions.rs:66-71`, `97-103`, `132-139`. `guided.rs:81-94` also repeats `Two::add` (`search/mod.rs:31`), and `Two` (15-21) has the same fields as the public `Neighbours` (7-13).
- **Proposal** (`av-features`, as the parent trait of `search::Element`):
  ```rust
  pub trait Value: Copy + Send + Sync + 'static {
      fn of(descriptors: &Descriptors) -> Option<&[[Self; 128]]>;
      fn wrap(values: Vec<[Self; 128]>) -> Descriptors;
  }
  ```
  `photometric.rs:78`, before: two arms of eight lines with a closure each. After:
  ```rust
  Some(false) => match_typed::<u8>(options, kind, regions, pairs, out, progress),
  Some(true) => match_typed::<f32>(options, kind, regions, pairs, out, progress),
  ```
- **Saves:** 45 removed, 22 added: 23 (estimate), with the use of `Two` in `guided.rs`.
- **For a C API:** helps: the enum stays the one public type, and a third element type is one `impl`.
- **Risks:** `Two::add` compares in another order than `guided.rs` but keeps the same two for ties and NaN: the first of equals stays, NaN never enters.
- **Effort:** small.
- **Verdict:** do it.

### 12. Small ones of the same kind, together
Each is exact, needs no design and has no risk for numbers:

| What | Where | Saves |
| --- | --- | --- |
| Pixels to the frame of an `Undistortion` and back, as two methods | `av-camera/src/undistort.rs:164-172`, `226`; `distort.rs:67-76`; `undistort_parameters.rs:26-29`; `projector.rs:399-401` | 14 |
| `params.get(i).copied().unwrap_or(0.0)` as a method (closures, 7 times) | `undistort.rs:59`, `185`, `240`; `undistort_parameters.rs:43` and others in `av-camera` | 0, but one rule |
| The bend of `Radial4` (`q`, `m11`, `m12`, `m22` and the signs) | `undistort.rs:283-289`, `distort.rs:204-210`, `undistort_parameters.rs:82-88` | 10 |
| The ratio that `frame()` already gives, made public | `calibration/lens/mod.rs:203-207`, `lens/lines.rs:119-123`, `lens/boards.rs:124-128` | 12 |
| `Undistortion::with(offset, params)` | `calibration/undistortion.rs:42-47`, `lens/lines.rs:68-70`, `lens/boards.rs:162-164` | 6 |
| `downsample`, letter for letter the same, and the size of an octave | `vlfeat/sift.rs:606-618`, `112-118`; `vlfeat/scalespace.rs:162-174`, `22-25` | 18 |
| Gradient and Hessian of the difference of Gaussians, given a closure for a sample | `vlfeat/covdet.rs:614-629`, `vlfeat/sift.rs:305-319` | 8 |
| `cross_matrix()` written out; `transfer_distance` written out | `av-matching/src/known_poses.rs:50-51`; `geometry/growing.rs:59-60` | 3 |
| `Linear { residuals, jacobian }` that gives the part of one residual block, in place of three slices and a layout | `av-solver/src/schur.rs:276`, `342`, `481`, and the 8 arguments at 325 | 8 |

Together 79. In the last row of `vlfeat`, only the derivatives are shared: the two `refine` differ in what they do with a system that cannot be solved and in where they round.
- **Effort:** small. **For a C API:** neutral. **Verdict:** do it, when the files are open anyway.

## Worth trying

### 13. One type for images
- **Now:** a width, a height and a vector, defined at least 11 times: in this part `checkerboard/corners.rs:22` (`Gray`, f32), `keyframe/selection.rs:51` (`Gray`, u8), `keyframe/flow.rs:26` (`Plane`, f32, public); in `av-image` `GrayImage`, `RgbImage`, `Mask` (`pixels.rs:20`, `58`, `132`), `Map`, `Map8` (`map.rs:12`, `84`), `LinearImage` (`linear.rs:53`), `RgbaImage` (`rgba.rs:14`); `av-mesh/src/texturing.rs:94` (`Image3`). `vlfeat` and `sift` pass slices with width and height instead. `row(y)`, "the same size filled with", and "row by row in parallel" are written again for each (`corners.rs:61-89`, `selection.rs:57-68`, `flow.rs:32-56`).
- **Proposal** (`av-image`):
  ```rust
  pub struct Image<T> { pub width: usize, pub height: usize, pub pixels: Vec<T> }
  pub type RgbImage = Image<[u8; 3]>;
  impl<T> Image<T> {
      pub fn row(&self, y: usize) -> &[T];
      pub fn like<U>(&self, pixels: Vec<U>) -> Image<U>;
      pub fn map<U>(&self, f: impl Fn(&T) -> U) -> Image<U>;
  }
  ```
  `selection.rs:62`, before:
  ```rust
  fn plane(&self) -> Plane {
      Plane {
          width: self.width,
          height: self.height,
          values: self.values.iter().map(|&v| f32::from(v)).collect(),
      }
  }
  ```
  after: gone, the caller writes `gray.map(|&v| f32::from(v))`.
- **Saves:** in this part about 40; [images](images-scenes.md) has the rest of the workspace.
- **For a C API:** helps a lot: one image handle with an element type.
- **Risks:** none for numbers if the filters stay as they are (see "Should stay apart"). Many renames (`values`, `set`, `pixels`).
- **Effort:** medium.
- **Verdict:** worth trying, for the API more than for the lines.

### 14. A generic kernel for pairs of rays
- **Now:** after 2, `SphericalKernel`, `RotationKernel` and `RayKernel` (`kernels.rs:353-564`) are still three structs of `x`, `y` with the same constructor, `len` and picking of a sample, about 170 lines; `RayKernel` is two kernels in one, with `if self.rotation_only` in four methods.
- **Proposal:**
  ```rust
  pub trait RayModel { const SAMPLES: usize; const MODELS: usize; const DIMENSION: f64; const SQUARED: bool = true;
      fn fit(x: &[Vector3<f64>], y: &[Vector3<f64>], models: &mut Vec<Matrix3<f64>>);
      fn error(model: &Matrix3<f64>, x: Vector3<f64>, y: Vector3<f64>) -> f64; }
  pub struct RayPairs<M> { x: Vec<Vector3<f64>>, y: Vec<Vector3<f64>>, log_alpha0: f64, of: PhantomData<M> }
  ```
  `nodal.rs:196`, before `RotationKernel::new(world, rays)`, after `RayPairs::<Rotation>::new(world, rays, PI)`.
- **Saves:** 170 become about 130: 40 (estimate); `relative_pose.rs:99-105` then needs a branch for its two models.
- **For a C API:** neutral.
- **Risks:** none for numbers. It adds a trait and marker types to a place that is easy to read today.
- **Effort:** small.
- **Verdict:** worth trying after 2, not needed.

### 15. Writing Jacobians
- **Now:** matrices are put into row-major blocks by loops over indices: `bundle.rs:86-92`, `233-238`, `263-269`, `400-405`, `512-520`, `rotation_averaging.rs:73-80`, `smoothness.rs:163-169`, `calibration/undistortion.rs:72-81`, `lens/mod.rs:290-296`; or by transposing first (`lens/boards.rs:180-191`). Vectors are read from slices by naming indices at 14 places in `bundle.rs`. A wrong width here is a silent error.
- **Proposal** (`av-solver`):
  ```rust
  /// Writes `by` into a block's row-major Jacobian of `width` columns, from a row and column on.
  pub fn put<const R: usize, const C: usize>(jacobian: &mut [f64], width: usize, at: (usize, usize), by: &SMatrix<f64, R, C>);
  ```
  `bundle.rs:263`, before: a loop of seven lines. After:
  ```rust
  put(by_pose, 6, (0, 0), &by_rotation);
  put(by_pose, 6, (0, 3), &-by_point);
  put(by_position, 3, (0, 0), &by_point);
  ```
- **Saves:** 55 removed, 30 added: 25 (estimate).
- **For a C API:** neutral.
- **Risks:** the same numbers. `Reprojection::evaluate` is the hottest function of the bundle adjustment: compare times. `av-solver` works on slices without `nalgebra` in its interface today; the function could be in `av-sfm` and lose the two users in other crates.
- **Effort:** small.
- **Verdict:** worth trying.

### 16. Cancelling long work
- **Now:** all long functions take `&Progress` (`av-system/src/progress.rs`), the one consistent way through these crates, and run in the current thread pool, so a caller can choose the threads. None can be stopped. Most return no `Result` for it (`triangulate_tracks`, `photometric` inside) or return errors of their own.
- **Proposal:** not a second parameter. `Progress` gets `cancel()` and `check(&self) -> Result<(), Cancelled>`; functions that return a `Result` get a variant `#[error(transparent)] Cancelled(#[from] Cancelled)` and check once for each item. The solver takes `Options::keep_going: Option<&dyn Fn() -> bool>`, asked once for each iteration.
- **Saves:** none, about +60 lines in this part.
- **For a C API:** needed for it, and for stopping a node in the plugin library without ending the process.
- **Risks:** what was already changed in a scene must be said (`adjust` writes at the end, `expand` as it goes).
- **Effort:** medium. See [programs](programs.md), 5.
- **Verdict:** worth trying, together with the API.

## Not worth it

### 17. The enum of cost functions
`bundle.rs:586-625` passes two methods on to seven variants (40 lines). Six are boxed already, so `enum Cost { Reprojection(Reprojection), Other(Box<dyn CostFunction + 'a>) }` would do, and keep the frequent one without dynamic dispatch. It saves 14 lines and loses the list of what an adjustment consists of. Harmless, but small.

### 18. Derivatives of the camera models by dual numbers
- **Now:** each model's formula stands beside its derivatives: 6 distortions in `av-camera/src/distort.rs:16-61`, `projector.rs:12-136`, `undistort.rs:54-145`; 5 undistortions in `undistort.rs:239-297`, `distort.rs:128-242`, `undistort_parameters.rs:42-148`.
- **Idea:** the formulas generic over a number, `fn undistort<S: Scalar>(params: &[S], p: [S; 2]) -> [S; 2]`, evaluated with dual numbers for derivatives, as Ceres does for upstream. About 300 lines less.
- **Why not:** the last bits of derivatives change, and with them the steps of the solver; points on the axis need special cases that a dual number gets wrong (0/0 in `r / tan r`); and it is slower: the written derivatives take a seventh of the time of upstream's automatic ones (`docs/agents/sfm.md`). A trait with one type for each model (instead of `match` on the kind) only moves the same lines and makes the kind, which files and a C API have as a value, harder to handle.
- **But:** dual numbers would be a good *test*, checking all derivatives to 1e-12 without upstream. That would be new lines, not fewer.

### 19. Others looked at
- `av-calibration/src/lens/lines.rs:128-202` and `boards.rs:244-319`: both set up offset, parameters and what is free (14 lines each). A shared struct for the blocks saves about 6.
- The three histograms in `av-sfm/src/statistics.rs:141-196`: a helper saves about 5 lines and hides three different rules for the number of bins.
- Results of `acransac` (`Estimate`) and `lo_ransac` (a tuple): one type saves nothing, though `Option<Estimate>` with never empty inliers would make the checks at `geometry/mod.rs:248-249`, `nodal.rs:198-203` and `similarity.rs:151` alike. Note that `similarity::estimate_with_inliers` needs the case "a model, but no inliers".
- File errors `Read`, `Write`, `Format` with a path (`checkerboard/file.rs:12-20`, `color_checker/file.rs:10-18`): two here; worth it only if one type serves the whole workspace.
- A trait for minimal solvers: they are functions `(&x, &y, &mut models)` already, and the kernels are the abstraction.
- Typestate or builders for `Problem`: its blocks are made in loops of unknown length, and what can go wrong is asserted at `problem.rs:218`.

## Should stay apart

These look the same and are not, and most say so in a comment:
- The three angles between vectors in `av-numeric/src/angle.rs`, the two decompositions of a projection matrix, and the three inverses (`av_numeric::inverse`, nalgebra's, `schur.rs`'s by cofactors as Ceres): they round differently, as upstream's do.
- `rotation_log` and `rotation_vector`; `bundle.rs:41` `rotate` and `rotation_exp`: a logarithm and a rotation as Ceres and as Eigen have them.
- `Intrinsic::project` and `back_project` against `Projector::project` and `lift`: the same mapping, rounded in another order.
- `triangulate` (`av-multiview`, relative pose) and `point_from_rays`; `rotation` and `similarity::fit`.
- Homographies: `four_points`, the centred one in `geometry/growing.rs`, and `between` and `fit` in `calibration/color_checker/geometry.rs` (OpenCV's). Four methods with four results.
- Smoothing and gradients: `sift/contrast.rs`, `vlfeat/imopv.rs`, `vlfeat/sift.rs:571`, `checkerboard/corners.rs`, `keyframe/flow.rs`, `color_checker/prepare.rs`. They differ in the border (mirrored, repeated), in the kernel's length, and in whether multiplication and addition are fused, on which bit-exactness with upstream or OpenCV rests. Also the two `upsample`, which add four pixels at once or two by two, and the two bilinear resizings in `keyframe`, one in whole numbers.
- L*a*b* in `color_checker/search.rs:242-257` (OpenCV's constants, D65) and `correct.rs:127-154` (exact constants, any white).
- Gray by 9798, 19235, 3735 in `prepare.rs:35` and with red and blue swapped in `selection.rs:78`: upstream's mistake is kept in the second.
- Undistorted positions of a pair: `geometry/mod.rs:112-117` lets a view have no camera, `known_poses.rs` does not.
- `Sets` in `tracks.rs:108-139` over `DisjointSets`: LEMON's order of members.
- The choice of features in plain and DSP SIFT, whose order among equals differs.
- `solve_quadratic` and the roots in the line search of `av-solver`.
- The distance kernels for x86 and ARM in `search/exact.rs`.

## What stands in the way of a C API

- **Borrowed views at the surface:** `Tracks<'a>`, `bootstrap::Side<'a>`, `relative_pose::Side<'a>`, `Choice<'p>`, `KdForest<'a>`, `Exact<'a>`, `Camera<'a>`, `FrameReader<'a>`. The functions that take them are fine; the API needs owned handles for tracks (with the index by view that `Tracks` builds) and for a search index (with its descriptors). `Correspondences`, `RelativePose`, `Resection`, `Regions`, `Checkerboards`, `Checker` are owned already.
- **Tuples as results:** `(u32, u32)` for sizes and pairs, `(Similarity, Vec<usize>)`, `(Undistortion, f64)`, `(BoxStats, Histogram)`. Names cost little.
- **Errors:** every crate has `thiserror` enums, except `color_checker::correction` and two `FromStr` (`String`, `()`), which the API could not tell apart.
- **Panics on wrong input:** `Board::from_cells` (`checkerboard/board.rs:21`), `color_checker::detect` (`mod.rs:56`), `dense_flow` (`flow.rs:533`), `Problem::add_residual` (`problem.rs:218`), and `sfm.intrinsics[&id]` in `undistortion::replace_distortion` (`undistortion.rs:129`). Fine for Rust callers, but the API must check first or catch them.
- **Edits of a scene:** `SfmData` is public maps. A removed pose leaves views and observations that name it, which `repair` puts right. The API should offer the edits (`remove_pose`, `add_landmark`), not the maps.
- **Cancelling:** see 16.
- **In a program instead of a crate:** the join in 4; the reading of `sfm_pose_injecting.rs` and `panorama_init.rs` that places poses.

## Seen on the way, not about abstraction

- `av-calibration/src/undistortion.rs:69` puts the centre at half the size, `Undistortion::frame` (`undistort.rs:152`) at the size halved and cut to whole pixels. For an odd width or height the derivatives of `Radial` are therefore taken half a pixel off. The result hardly changes, since only the steps are affected. The same half is used at `lens/boards.rs:130` and `lens/mod.rs:202` for the middle of the image, where it need not be the same.

## Order and sum

1, 2, 9, 10 first (small, everything else touches the same lines); then 5; then 3, 4, 6, 7, 8, 11, 12 in any order. "Do it" adds up to 115 + 69 + 40 + 53 + 50 + 54 + 52 + 21 + 24 + 66 + 23 + 79 = 646 lines, plus tests. "Worth trying" adds about 105 and, for cancelling, costs 60.

## Read

In full: all files in `src` of av-core, av-numeric, av-graph, av-robust, av-solver, av-camera, av-multiview, av-features, av-matching, av-sfm, av-calibration (but for the numbers in `color_checker/patches.rs`) and av-keyframe; `docs/architecture.md`, `docs/agents/sfm.md`, the start of `scenes.md`.

In part, for the places named: `av-sfmdata/src/{lib,io,ply,gt}.rs`, `abc/`, `json/` and `usd/read.rs`, `av-image/src/{pixels,map,linear,rgba,write}.rs`, `av-system/src/progress.rs`, `av-mesh/src/texturing.rs`, `av-telemetry/src/statistics.rs`, `meshroom-core/src/{compute,process}.rs`, and the programs `sfm_triangulation`, `sfm_pose_injecting`, `panorama_init`, `import_e57`, `meshing`, `relative_pose_estimating`.

## Not covered

- Nothing was built or run in the workspace: savings marked "estimate" and the claims "same bits" rest on reading. Those for 2, 7 and 10 (`format_g`) deserve a test with random numbers.
- `docs/agents/features.md`, `camera-tracking.md`, `upstream-quirks.md` and `gaps.md` were not read in full; whoever takes up a proposal should look its files up there.
- Tests of these crates were only searched, not read.
- Whether outside users of `adjust` (9) or `cameras` (5) exist beyond the programs found by searching.
