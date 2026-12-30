# Programs, their command line and what runs them

Part of the [analysis of abstractions](README.md), which says how the parts fit together and settles where two of them propose the same.

Part: `plugins/alicevision` (59 programs), `av-cli`, `av-telemetry`, `av-system`, `meshroom-plugin`,
`meshroom-worker` and the programs of the other plugins (`depth`, `depth-fill`, `segmentation`,
`scene-preview`).

`P/` stands for `plugins/alicevision/src/programs/`, which has 17,258 lines. "Compiled" means a
sketch was built against the workspace's clap, and ran.

## In short

- 4,061 lines in the programs do nothing but declare options, about 5.2 for each of 777 `.arg(` calls.
  Every option is then read back by a string that only fails at run time. This is the largest saving
  by far (proposal 1).
- `av-cli` has the right contents but stops too early: it has no thread pool, no accessors, no
  argument builders, no reading and writing of scenes. Every program supplies these itself (2, 3).
- For a C API the obstacle is not the command line but the work that sits in the programs: the depth
  map driver, the meshing pipeline, image processing, HDR groups and the exports (4). Nothing can be
  cancelled either (5).
- `meshroom-plugin` and `meshroom-worker` need nothing.

| | Proposal | Lines saved | Verdict |
|---|---|---|---|
| 1 | Typed options from one small macro | about 1,900 | do it |
| 2 | One skeleton for all programs | about 320 | do it |
| 3 | Read and write scenes, meshes and folders in one way | about 210 | do it |
| 4 | Move the pipelines into crates | about 150, and about 2,900 lines move | do it, step by step |
| 5 | Cancelling through `Progress` | adds about 150 | do it, before the C API |
| 6 | One function for work limited by memory | about 75 | do it |
| 7 | Names as enums | about 70 | do it, along with 1 |
| 8 | One type for the range of views, one seed | about 50 | worth trying |

They add up to about 2,600 lines after what 5 adds, some 15 % of `P/`.

## Proposals

### 1. Typed options from one small macro

- Now:
  - `fn command()` in the 59 programs and the 5 of the other plugins: 4,061 lines, 777 options. The largest are
    `meshing.rs` (231 lines, 45 options), `depth_map_estimation.rs` (210), `texturing.rs` (206),
    `sfm_expanding.rs` (169), `image_processing.rs` (150).
  - The same argument builders, declared per file: 15 functions (`P/camera_init.rs:24`, `:32`,
    `P/depth_map_estimation.rs:30`, `P/depth_map_filtering.rs:19`, `P/meshing.rs:27`, `:39`,
    `P/hdr.rs:17`, `:21`, `:29`, `P/image_processing.rs:28`, `:32`, `:38`, `:45`, `P/warped.rs:105`,
    `:113`) and about 60 closures (about 260 lines, within the 4,061).
  - The same accessor over `ArgMatches` under several names (`get`, `value`, `text`, `int`, `real`,
    `flag`): 41 functions, 151 lines, for example `P/mesh_decimate.rs:71`,
    `P/sfm_triangulation.rs:122`, `P/warped.rs:130`, `P/texturing.rs:261`, `P/meshing.rs:283`,
    `P/image_processing.rs:353`; and 129 closures, 402 lines.
  - An option's name is written two or three times (`Arg::new("x").long("x")`, then `get("x")`), its
    type twice. A misspelt name or another type compiles and panics when run.
  - Options that several programs have are declared again in each: `randomSeed` in 12 places,
    `asciiMesh` 5, `outputViewsAndPoses` 6, `storageDataType` 6, `describerTypes` 6.
  - `P/meshing.rs:49` leaks strings to make the crate's defaults into clap's.
- Proposal: a struct for each program, declared together with its options by a macro of ours in
  `av-cli`. The macro only pairs a field with an ordinary expression that gives a `clap::Arg`, so that
  everything clap offers stays available (`.hide(true)`, `.value_name("count")`, a parser). The type
  of the field chooses parser and arity: `T`, `Option<T>`, `Vec<T>`.

  ```rust
  pub trait Value: Sized {                    // f64, u32, String, bool, enums, Option<_>, Vec<_>
      fn declare(arg: Arg) -> Arg;            // sets the parser and, for Vec, num_args and Append
      fn read(matches: &ArgMatches, id: &str) -> Self;
  }
  pub trait Options: Sized {
      fn declare(command: Command) -> Command;
      fn read(matches: &ArgMatches) -> Self;
  }
  ```

  `P/mesh_decimate.rs:14` before (49 lines, shortened here):

  ```rust
  fn command() -> Command {
      let count = |name: &'static str| {
          Arg::new(name).long(name).value_name("integer")
              .value_parser(value_parser!(u32)).default_value("0")
      };
      Command::new("aliceVision_meshDecimate")
          .about("AliceVision meshDecimate")
          .next_help_heading("Required parameters")
          .arg(Arg::new("input").long("input").short('i').required(true).help("Input mesh."))
          ...
          .arg(count("minVertices").help("Fewest output vertices. 0: no limit."))
  }
  // and where they are used
  let input: String = get(arguments, "input");
  let count = |name| get::<u32>(arguments, name) as usize;
  let factor: f64 = get(arguments, "simplificationFactor");
  ```

  after:

  ```rust
  av_cli::options! {
      struct Decimate {
          ["Required parameters"] {
              input: String = required("input", 'i', "Input mesh."),
              output: String = required("output", 'o', "Output mesh."),
          }
          ["Optional parameters"] {
              factor: f64 = number("simplificationFactor", "0",
                  "The share of the vertices to keep, between 0 and 1."),
              fewest: u32 = integer("minVertices", "0", "Fewest output vertices. 0: no limit."),
              ...
          }
          with { mesh: MeshFormat }           // --asciiMesh, shared by five programs
      }
  }
  // and where they are used: options.input, options.fewest, options.factor
  ```

  Compiled: the macro (108 lines with the traits and the usual kinds of options) and this program
  in both forms; then the real `command()` of `depthMapFiltering` and `sfmTriangulation` (below). The rendered help is equal, and values, a short option and `--flipNormals 1` are read
  correctly. What a program accepts does not change, since `av_cli::parse` stays as it is (names by
  prefix, `0/1/yes/on`, negative numbers with an exponent, an option given twice, help when there are
  no arguments).
- Tried on two real programs, with their `command()` as it is now next to the new form:

  | Program | Lines now | With the macro | Help | Answers to command lines |
  |---|---|---|---|---|
  | `depthMapFiltering` | 69 | 28 | equal | 10 of 11 equal |
  | `sfmTriangulation` | 87 | 31 | equal | 6 of 6 equal |

  At the usual width of 100 columns the new forms take about 70 lines together, not 59. The one
  answer that differs says "not in -2147483648..=2147483647" where the program's own parser says
  "number too large to fit in target type". Enums, lists and shared groups were read correctly.
  A field that is neither required nor has a default and is no `Option` still panics when it is read;
  a test that reads the defaults of every program finds that.

- Why not clap's derive: it works, but adds a procedural macro crate (`clap_derive` is not in
  `Cargo.lock`), and its defaults are against us in each of these: `bool` becomes a flag without a
  value, the value's name in the help becomes the field's in capitals, the final full stop of a help
  text is dropped, and `Vec` needs its arity stated. Every option would need attributes that say so,
  about as many lines as with our own macro.
- Why not only shared builders and accessors, without structs: it saves perhaps 700 of the lines and
  keeps the strings. It is a sensible first step if the macro is not wanted.
- Saves: about 1,900. An estimate made for every option from the length of its help text gives 2,336
  lines instead of 4,061 (1,725 fewer); the accessor functions are 151 and I count about 130 of the
  402 lines of closures; `av-cli` grows by about 110. Give or take 250. Files that already have short
  builders gain nothing (`image_processing.rs`, `sfm_split_reconstructed.rs`, `lidar_merging.rs`).
- For a C API: helps a little. The structs are of the command line and not for export, but the code
  that turns them into the crates' settings becomes plain field access.
- Risks: help or defaults change unnoticed. So first a test that writes, for each program, every
  option's name, short name, arity, default, value name, heading and help to a file, and compare
  before and after. The order of options in the help changes where a shared group is put at the end.
  rustfmt leaves the body of such a macro alone. A mistake in it gives a worse message than a mistake
  in plain code. The expression for an option is evaluated a second time for reading, which costs
  nothing that matters.
- Effort: medium (two days for all programs, which can be moved one at a time). Depends on nothing.
- Verdict: **do it**

### 2. One skeleton for all programs

- Now:
  - `pub fn run`: 59 in `P/`, 413 lines, all parse, call one function and finish. 49 are the same 8
    lines but for its name, 3 (`P/ldr_to_hdr_merge.rs:109`, `_calibration.rs`, `_sampling.rs`) add `hdr::on_threads`. The other plugins have 5 longer ones, not in the 413.
  - The thread pool: 31 places, 128 lines, always
    `ThreadPoolBuilder::new().num_threads(av_cli::threads(..)).build_global().context("cannot start the threads")`,
    for example `P/sfm_colorizing.rs:53`, `P/meshing.rs:421`, `P/sfm_expanding.rs:360`,
    `P/tracks_building.rs:168`, `P/depth_map_estimation.rs:755`.
    Five of them have a pool of their own instead of the global one.
  - It has drifted apart already:
    - 27 programs start no pool: 22 in `P/` and all five of the other plugins. Where these compute
      with rayon, `--maxCoresAvailable` has no effect: `P/export_animated_camera.rs`,
      `P/mask_eroding.rs` and `P/mask_processing.rs` do so themselves; the others were not followed
      into the crates.
    - `plugins/depth/src/program.rs:59`, `plugins/depth-fill/src/program.rs` and
      `plugins/segmentation/src/program.rs:89` end programs by hand and never finish the progress;
      `plugins/scene-preview/src/program.rs:90` does it with `av_cli::finish`.
- Proposal: `av_cli::run` parses, starts the threads, runs, finishes progress and telemetry and gives
  the exit code. What it hands over is plain data, not `ArgMatches`:

  ```rust
  pub struct Machine { pub threads: usize, pub memory: u64 }
  pub struct Program { pub name: &'static str, pub about: &'static str, pub most_threads: usize }

  pub fn run<O: Options>(
      program: Program,
      args: Vec<OsString>,
      work: impl FnOnce(O, &Machine, &Progress) -> anyhow::Result<()>,
  ) -> ExitCode;
  ```

  `P/sfm_colorizing.rs` before:

  ```rust
  pub fn run(args: Vec<OsString>) -> ExitCode {
      let matches = match av_cli::parse(command(), args) {
          Ok(matches) => matches,
          Err(code) => return code,
      };
      av_cli::finish(color_scene(&matches))
  }
  fn color_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
      let path = |name| arguments.get_one::<String>(name).expect("is required");
      let [reading, coloring, writing] = av_cli::progress().steps([...]);
      ...
      rayon::ThreadPoolBuilder::new()
          .num_threads(av_cli::threads(arguments, 0))
          .build_global()
          .context("cannot start the threads")?;
  ```

  after:

  ```rust
  pub fn run(args: Vec<OsString>) -> ExitCode {
      av_cli::run(PROGRAM, args, color_scene)
  }
  fn color_scene(options: Colorize, _: &Machine, progress: &Progress) -> anyhow::Result<()> {
      let [reading, coloring, writing] = progress.steps([...]);
  ```
- Saves: about 320. 413 lines become about 180, the 128 of the pools go but for a constant where a
  program has a limit, `av-cli` grows by about 35. Sure to within 50.
- For a C API: helps. Work no longer sees `ArgMatches` or the global progress; `Machine` is what a C
  caller would fill in too.
- Risks:
  - Programs that ignore `--maxCoresAvailable` today would follow it. That is what the option says,
    but it is a change.
  - Results must not depend on the number of threads. To be checked where a crate or program asks for
    it: `crates/av-keyframe/src/selection.rs:504`, `P/keyframe_selection.rs:305`,
    `crates/av-panorama/src/compose.rs:423`, `crates/av-panorama/src/contact_sheet.rs:84`,
    `crates/av-matching/src/geometry/growing.rs:193`. For the first, programs that already set a pool
    are affected today.
  - Keep the global pool in the programs. `on_gpus` (`P/mod.rs:173`) starts threads of its own, and
    rayon calls from those use the global pool, not one that is only installed around the work. A C
    API that must not touch the caller's global pool has to install its own inside those threads too.
- Effort: small to medium (a day); without 1 it works with `&ArgMatches` as the first argument.
- Verdict: **do it**

### 3. Read and write scenes, meshes and folders in one way

- Now (statements with the lines they take):
  - `av_sfmdata::load` 52 times, 147 lines, with four wordings of the same message ("cannot read the
    SfMData file", "the input SfMData file '..' cannot be read", the same with a capital and a full
    stop, "cannot read"): `P/sfm_colorizing.rs:50`, `P/meshing.rs:415`, `P/sfm_triangulation.rs:179`,
    `P/warped.rs:101` and so on.
  - `av_sfmdata::save` 37 times, 104 lines; `create_dir_all` 30 times, 56 lines; `Mesh::read` 7
    times, 20 lines; `tracks::load` 9 times, 18 lines.
  - "Views, intrinsics and poses" as a literal of 8 fields: `P/camera_init.rs:336`,
    `P/nodal_sfm.rs:162`, `P/sfm_bootstrapping.rs:326`, `P/sfm_expanding.rs:386`,
    `P/sfm_transfer.rs:225`, `P/sfm_transform.rs:404`. `Parts` has only `ALL` and `ALL_DENSE`
    (`crates/av-sfmdata/src/lib.rs:400`).
  - The cause: `av_sfmdata::Error` names the file for errors of the system only. `Json`, `Usd`, `Ply`,
    `Alembic` and `Invalid` do not (`crates/av-sfmdata/src/io.rs:13`), so each caller has to.
    `av_image::Error` names it always, and its callers need no context.
- Proposal: errors name the file themselves, and the constant exists.

  ```rust
  // av-sfmdata
  #[error("cannot {action} the scene '{path}': {source}")]
  pub struct FileError { action: Action, path: PathBuf, source: Error }
  pub fn load(path: &Path) -> Result<SfmData, FileError>;
  pub fn save(data: &SfmData, path: &Path, parts: Parts) -> Result<(), FileError>;
  impl Parts { pub const CAMERAS: Self; pub const NONE: Self; }
  // av-system
  pub fn create_folder(path: &Path) -> Result<(), FolderError>;       // names the folder
  pub fn create_folder_of(file: &Path) -> Result<(), FolderError>;    // nothing for a bare name
  ```

  `P/sfm_expanding.rs:384` before:

  ```rust
  let cameras: String = get(arguments, "outputViewsAndPoses");
  if !cameras.is_empty() {
      let parts = Parts {
          views: true, intrinsics: true, extrinsics: true,
          ancestors: false, structure: false, observations: false,
          surveys: false, constraints: false,
      };                                                  // 10 lines as formatted
      save(&sfm, &cameras, parts)?;
  }
  ```

  after:

  ```rust
  if let Some(path) = &options.cameras.output {
      av_sfmdata::save(&sfm, path, Parts::CAMERAS)?;
  }
  ```
- Saves: about 210: loading 85, saving 60, folders 25, meshes and tracks 20, `Parts` 55, less about 35
  added. Fairly sure; the crates' own callers were not counted.
- For a C API: helps. A library's error must say which file it is about without the program's help.
- Risks: wording of messages only. If a caller keeps its context, the file is named twice, so all
  callers change in one go. An empty text for "do not write" must stay accepted.
- Effort: small to medium (a day).
- Verdict: **do it**

### 4. Move the pipelines into crates

- Now: `CLAUDE.md` says a program reads options and files and the work is done in `crates/av-*`. These
  programs do the work themselves:

| What | Where now | Goes to |
|---|---|---|
| Settings fitted to the cameras, plan of tiles, matching a view, merging tiles | `P/depth_map_estimation.rs:280-740` | `av-depthmap` |
| GPUs and sharing out among them | `P/mod.rs:147`, `:173` | `av-depthmap` |
| Filtering the depth maps of a view | `P/depth_map_filtering.rs:178-250` | `av-mvs` or `av-depthmap` |
| Cloud, tetrahedra, graph, cut, mesh | `P/meshing.rs:530-600` and again `P/lidar_meshing.rs:94-171` | `av-fusecut` |
| The dense cloud as a scene | `P/meshing.rs:314-352` | `av-fusecut` |
| Parts of a lidar scene and their file | `P/lidar.rs` | `av-fusecut` |
| Smooth, filter by size; unwrap, subdivide, texture | `P/mesh_filtering.rs:147`, `P/texturing.rs:273`, `:294` | `av-mesh` |
| Steps, metadata, one image, the scene's cameras after | `P/image_processing.rs:362-694` | `av-imageproc` |
| How to store and compress images, header | `P/storage.rs` | `av-image` |
| Undistortion, ST maps, regions | `P/export_animated_camera.rs:134-235`, `P/export_distortion.rs:405-456`, `P/export_images.rs:146-255`, `P/export_meshroom_maya.rs:48` | `av-imageproc` |
| Nuke nodes for lenses | `P/export_distortion.rs:72-400` | `av-calibration` |
| Groups of exposures, reading them, writing the merged | `P/hdr.rs:134-326`, `P/ldr_to_hdr_merge.rs:205-380` | `av-hdr`, which then needs `av-image` |
| Places of warped images, seams, compositing | `P/warped.rs:22-103`, `P/panorama_seams.rs:48`, `P/panorama_compositing.rs:75` | `av-panorama`, which then needs `av-sfmdata` |
| Finding a view, gizmo and marker transforms | `P/sfm_transform.rs:152-325` | `av-sfm` |

- Proposal: one function for each stage that takes plain settings, data and `&Progress`. The best first
  one, because the code is there twice (`P/meshing.rs` and `P/lidar_meshing.rs:147-170`):

  ```rust
  // av-fusecut
  pub struct SurfaceSettings {
      pub graph: GraphSettings,
      pub filter: HallucinationFilter,
      pub connected_helper_points: i32,      // the type create_mesh has
  }
  /// The surface in the cloud, and the cameras that see each of its points.
  pub fn surface(
      cloud: &PointCloud, cameras: &Cameras, settings: &SurfaceSettings, progress: &Progress,
  ) -> Result<(Mesh, PointsCams), Error>;
  ```

  `P/lidar_meshing.rs:147` before:

  ```rust
  gathering.then(&dividing);
  let tetrahedra = Tetrahedralization::new(&cloud.coords)?;
  dividing.then(&weighing);
  let settings = GraphSettings { ... };
  let mut filler = GraphFiller::new(&cameras, &cloud, &tetrahedra, settings);
  filler.build(&weighing);
  weighing.then(&cutting);
  let full = filler.binarize();
  cutting.then(&building);
  let mut mesher = Mesher::new(&cloud, &tetrahedra, full);
  mesher.graph_cut_post_processing(&HallucinationFilter { ... });
  let mesh = mesher.create_mesh(0);
  let (mesh, _) = post_process(&mesh, &cloud.points_cams())?;
  Ok(mesh)
  ```

  after:

  ```rust
  gathering.then(&cutting);
  let settings = SurfaceSettings { graph: ..., filter: ..., connected_helper_points: 0 };
  Ok(surface(&cloud, &cameras, &settings, &cutting)?.0)
  ```

  In `meshing.rs` the raw cloud is written between the tetrahedra and the graph, but needs only the
  cloud, so it can be written before.

  Two more duplicates go with the move:
  - Naming the output files: `P/image_processing.rs:447` and `P/color_checker_correction.rs:130`,
    about 45 lines each, differ in what they compare to find an overwritten source (only the second
    resolves the paths) and in one message. One function in `av-image` that takes
    `(source, stem)` pairs; the stricter comparison would then be in both.
  - Sampling through a camera: `P/export_animated_camera.rs:203`, `P/export_distortion.rs:430` and
    `P/export_images.rs:228` have the same loop with another function for the position and another
    color outside. One `resample(image, size, outside, |x, y| -> Vector2<f64>)`.
- Saves: about 150 (surface 35, naming 40, sampling 45, the rest in smaller pieces). Not very sure, and
  not the reason to do it. By the line ranges above, about 2,900 lines move.
- For a C API: this is what it depends on most. Without it there is no function to export for depth
  maps, meshing, image processing or HDR.
- Risks: none for numbers if code is moved as it is; the exports' order of operations and `f32`/`f64`
  steps must stay (see "Should stay apart"). `anyhow` in the moved code has to become the crates' own
  errors, which is most of the work. Two crates gain a dependency (table); neither makes a cycle.
- Effort: large altogether, but each row stands alone (hours to a day). Unit tests move along.
- Verdict: **do it**, one row at a time: meshing, depth maps, image processing, HDR, exports.

### 5. Cancelling through `Progress`

- Now: nothing in the code base can be cancelled; a program is killed. The long functions of the crates
  already take `&Progress` (32 lines in 19 files of `crates/av-*/src` have it) and count items in their
  loops (25 `add(1)`). They get it as an argument and not from the global `root()`, which is right.
- Proposal: a flag that a tree of tasks shares.

  ```rust
  pub struct Progress { task: Arc<Task>, stop: Arc<AtomicBool> }   // a step clones `stop`
  pub struct Cancelled;                                            // an Error
  impl Progress {
      pub fn cancel(&self);
      pub fn check(&self) -> Result<(), Cancelled>;                // one relaxed load
  }
  ```

  Call site, the loop over views of `on_gpus` (`P/mod.rs:173`), before and after:

  ```rust
  if stop.load(Ordering::Relaxed) { return; }
  if let Err(error) = work(client, &mut kept, items.start + item) { ... }

  if stop.load(Ordering::Relaxed) { return; }
  if let Err(error) = progress.check().map_err(Into::into)
      .and_then(|()| work(client, &mut kept, items.start + item)) { ... }
  ```

  Compiled, with an earlier form of the function of 6 and std's threads.
- Saves: nothing; adds about 150 lines (30 in `av-system`, one variant in the errors of about 10 crates,
  a line in each long loop).
- For a C API: a caller with a window needs it, and adding it later changes the errors of many functions.
- Risks: functions that return no `Result` today have to (`GraphFiller::build`, for one). Check once an
  item and never inside a loop over pixels. A cancelled run must not leave half a file: `av_sfmdata`
  writes JSON through a replacement (`crates/av-sfmdata/src/io.rs:147`); other writers were not checked.
- Effort: medium.
- Verdict: **do it**, but only when the C API is started or Meshroom's stop button should end programs
  cleanly.

### 6. One function for work limited by memory

- Now: as many images side by side as memory allows, errors logged and counted, the others going on.
  Four times the same 25 to 30 lines, and once in another form with the same formula:
  `P/image_processing.rs:760-805`, `P/export_images.rs:548-590`, `P/color_checker_correction.rs:288-333`,
  `P/color_checker_detection.rs:242-279`, `P/checkerboard_detection.rs:165-187` (in blocks, where the
  slowest image of a block holds up the next). The formula
  `(memory / per_image).clamp(1, (threads / 4).max(2))` is written five times.
- Proposal:

  ```rust
  impl Machine {
      /// Runs `work` for each job, as many at once as `bytes` for each allow. Errors are logged
      /// and stop nothing. The results are in the jobs' order; the error says how many failed.
      pub fn each<J: Sync, T: Send>(
          &self, jobs: &[J], bytes: u64, progress: &Progress,
          work: impl Fn(usize, &J) -> anyhow::Result<T> + Sync,
      ) -> (Vec<Option<T>>, usize);
  }
  ```

  `P/export_images.rs:553` before: the pool, two counters, the scope, the loop and the count, 28 lines.
  After:

  ```rust
  reading.then(&exporting);
  let (_, failed) = machine.each(&jobs, per_image, &exporting, |_, job| {
      tracing::info!("Process image {}", job.source.display());
      process_image(&settings, job)
  });
  exporting.then(&writing);
  ```
- Saves: about 75: five times about 22 lines, less 35 for the function.
- For a C API: helps if it is in `av-system` (which then needs rayon) and not in `av-cli`, since the
  stages of 4 need it.
- Risks: `image_processing` and `export_images` save the scene before they report failed images, the
  others stop first; returning the count leaves that to each. The messages with the image's name go into
  the closure. The checkerboard detection gets another schedule, not other results, as each image
  stands alone.
- Effort: small. After 2 (`Machine`).
- Verdict: **do it**

### 7. Names as enums

- Now: `av_core::named_enum!` (`crates/av-core/src/lib.rs`) gives an enum with names, `Display` and
  `FromStr`. The programs' own choices do not use it and write out both directions, or keep strings:
  `P/storage.rs:18`, `P/hdr.rs:134`, `P/mesh_filtering.rs:17`, `P/sfm_transfer.rs:15`,
  `P/export_animated_camera.rs:105`, `P/texturing.rs:21`, `:36`, `P/export_images.rs:26`,
  `P/sfm_transform.rs:37`. Strings matched again far from their list: `P/panorama_compositing.rs:113`,
  `P/panorama_init.rs:156`, `P/meshing.rs` (partitioning and repartition, with the error "Partitioning
  mode is not defined" for what clap could refuse).
- Proposal: use it, with a second macro arm for other spellings and a list of the names for the error.
  `P/mesh_filtering.rs:16` before is an enum of 6 lines and a parser of 8; after:

  ```rust
  named_enum! {
      /// Which part of the surface an operation is for.
      Subset as "subset" {
          All = "all", SurfaceBoundaries = "surface_boundaries", SurfaceInnerPart = "surface_inner_part",
      }
  }
  ```

  and `subset: Subset = choice("filteringSubset", "all", SUBSETS)` as an option of 1.
- Saves: about 70 of about 130.
- For a C API: helps, as a closed enum becomes a C enum and a string does not.
- Risks: `named_enum!` ignores case. `P/texturing.rs:36` does not today, so it would accept more. The
  error must go on listing what is allowed. `Remapping` belongs to `av-mesh` and is declared there.
- Effort: small, best along with 1.
- Verdict: **do it**

### 8. One type for the range of views, one seed

- Now:
  - `rangeStart` and `rangeSize` are read in five ways: `P/depth_map_estimation.rs:762` and
    `P/depth_map_filtering.rs:136` (the same 12 lines; size -1 is all, a start past the end is empty),
    `P/checkerboard_detection.rs:138` and `P/panorama_warping.rs:73` (the same 11 lines; start -1 is
    all, one past the end is an error), `P/hdr.rs:302`, `P/feature_extraction.rs:168`,
    `P/export_images.rs:404`; and `skip`/`take` in `plugins/depth/src/program.rs:85` and likewise in
    `segmentation` and `scene-preview`.
  - `rangeIteration` and `rangeBlocksCount` have one function already, `P/mod.rs:106`.
  - `--randomSeed` has three: `P/mod.rs:69` (any negative number is random), `P/hdr.rs:102` and
    `P/sfm_transform.rs:349` (only -1 is; other negative numbers are used as they are).
- Proposal: `Range { start, size }` as a group of options of 1, with
  `fn of(&self, count: usize) -> anyhow::Result<std::ops::Range<usize>>`, and `Seed(Option<u32>)`.

  ```rust
  // P/panorama_warping.rs:73, 11 lines, becomes
  let range = options.range.of(count)?;
  ```
- Saves: about 50.
- For a C API: neutral.
- Risks: programs would have to agree on a start past the end (error or nothing to do) and on a size of
  -1. Meshroom sends neither, as far as the programs show, but upstream differs here, so it is for the
  user to decide. Without that decision, only the two pairs that are equal today can be joined (about
  25 lines). For a seed, only negative numbers other than -1 change.
- Effort: small, after 1.
- Verdict: **worth trying**

## Small things, to do in passing

- `crates/av-telemetry/src/listener.rs`: `.lock().unwrap_or_else(PoisonError::into_inner)` 13 times
  (`:56`, `:111`, `:124`, `:130`, `:148`, `:157`, `:171`, `:176`, `:191`, `:248`, `:256`, `:261`, `:298`),
  mostly over 4 or 5 lines. A private `fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T>`
  saves about 30.
- `let share = |asked, weight| if asked { weight } else { 0.0 }` in `P/meshing.rs:390`,
  `P/texturing.rs:357`, `P/export_animated_camera.rs:421`, `P/panorama_init.rs:348`: one line each, so
  leave it, or `Progress::share` if 2 is done.
- `depth_{stem}.exr` is a name that `plugins/depth`, `plugins/depth-fill` and
  `P/depthmap_tracks_injecting.rs` must agree on. One function in a crate, for safety and not for lines.

## Not worth it

- **A trait `Program`** with a type for the options and a method for the work: `av_cli::run` with a
  function does the same without 64 `impl` blocks.
- **A macro for the plugins' `main.rs` and `lib.rs`**: 9 and about 4 lines in each of the plugins.
- **Drawing steps of the progress from a macro**: the weights and names are the content; `steps` and
  `then` are as short as it gets.
- **A common type for `av_system::progress::Snapshot` and `av_telemetry::protocol::Task`**: it would put
  serde into `av-system` and tie the wire format to it.
- **Anything in `meshroom-plugin` or `meshroom-worker`**: one exported function, one place that catches
  panics, one loader.

## Should stay apart

- **`av_image::remap_by` and the loops that undistort** (4). They look alike, but `remap_by` widens its
  filter by how far the map moves between neighbours, while the loops take one linear sample for each
  pixel. Using one for the other changes pixels. The proposed `resample` stands beside it.
- **The two `region_of_definition`** (`P/export_animated_camera.rs:160`, `P/export_images.rs:146`): one
  rounds, the other cuts, and they go through the cameras differently, as upstream does. Side by side in
  one crate, with a line on the difference.
- **Patterns for paths** (`P/image_input.rs`, `P/animation.rs`, `P/convert_sfm_format.rs`,
  `P/sfm_transform.rs:152`): each escapes other characters, as upstream does. Only the last two are equal.
- **Lists of describer types**: `P/feature_matching.rs` and `P/feature_extraction.rs` keep the order
  given, which decides the order of what is written; `P/tracks_building.rs` sorts;
  `P/sfm_transform.rs:221` may be empty.
- **`on_gpus` and the function of 6**: the first has a state for each GPU, takes neighbours together and
  stops at the first error.
- **`picture.rs` of `plugins/depth` and `plugins/segmentation`**: they round differently and have
  other sizes, as the models want.

## Read

In full: every file in `plugins/alicevision/src` and its `build.rs`; `crates/av-cli`, `av-telemetry`,
`av-system`, `meshroom-plugin`, `meshroom-worker` (sources); `program.rs`, `main.rs`, `lib.rs` of the
other plugins and `video_program.rs` of `segmentation`; `plugins/neural`. In part, for the proposals:
`av-core/src/lib.rs`, `av-sfmdata/src/lib.rs` and `io.rs`, `av-image/src/lib.rs` and `remap.rs`,
`av-camera/src/undistort.rs`, the crates' `Cargo.toml`.

## Not covered

- `crates/av-system/src/processor/x86.rs`; the plugins' files that are not programs (`fill.rs`,
  `blender.rs`, `overlay.rs`, `network.rs`, `sam3`, `video.rs`, `masks.rs`, `weights.rs`); the tests,
  but for `av-cli`'s.
- Whether results depend on the number of threads in the places named in 2, and which of the 22 programs
  without a pool reach rayon in their crates.
- Nothing was built in the workspace and no test was run. The savings are estimates from counted lines,
  except where a sketch is named.
