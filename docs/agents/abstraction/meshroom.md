# Meshroom: interface, engine, commands, bundler

Part of the [analysis of abstractions](README.md), which says how the parts fit together and settles where two of them propose the same.

Paths: `ui/` = crates/meshroom/src, `core/` = crates/meshroom-core/src, `cli/` = crates/meshroom-cli/src. Line counts are of `cleanup` (30,045 lines of source in this part). P, I and T numbers are those of the list of known bugs.

Two kinds of proposal: those that remove lines (1, 2, 4, 5, 6, 7) and those that mostly move or type things and are worth it for bugs or for the C API (3, 8, 9, 10). Together about 500 lines fewer, 2 % of this part: the code is dense already, and its size is mostly what it does. The better reason for this work is the bugs: ten of the known ones become impossible or hard to write, two more in part.

**How sure:** counts are by grep and by reading. "Saves" is lines of the places listed minus an estimate of the new code; where the new code was written (formatted, compiled and run) that is said. Nothing was tried in the crates themselves.

## Engine

### 1. Links as values, and one graph of dependencies
- Now: a link is text, `Node.list[0].item`, cut apart where it is needed.
  - Cut at the first dot in 15 places: ui/graph.rs:202, 1492; ui/model.rs:492, 546; ui/inspector.rs:302; core/edit.rs:220, 504, 950; core/compute.rs:340; core/project.rs:142; core/evaluate.rs:334, 683, 711, 771; cli/compute.rs:147.
  - Three parsers of paths: core/edit.rs:57-94 (`Step`, `steps`, `path_text`), core/evaluate.rs:966-990 (`find`), ui/model.rs:639 (`root`). They differ on bad input: `steps` skips `[x]`, `find` gives `None`.
  - Two walks that collect links: core/project.rs:110-147, core/edit.rs:179-203 with `links_to` 549-565.
  - The graph is walked by hand eight times. Depth: core/compute.rs:427-446, core/edit/layout.rs:29-46, ui/model.rs:461-469 and 588-610. Reach: core/edit.rs:598-620 (`descendants`), 929-942 (`ancestors`), ui/model.rs:436-450. Cycle: core/edit.rs:900-926. Two of them build the sources first (compute.rs:331-347, layout.rs:22-27).
  - About 300 lines. `descendants` reads the JSON of the whole project once for each node it reaches, and the menu of the graph calls it in every frame it is open.
- Proposal: in `core/links.rs`:
  ```rust
  pub struct AttributePath(Vec<Step>);                 // FromStr, which refuses "a[x]", and Display
  pub struct Place { pub node: String, pub path: AttributePath }
  pub struct Link { pub from: Place, pub to: Place }
  pub struct Graph { /* names, index, sources, users */ }

  impl Project {
      pub fn links(&self) -> Vec<Link>;                // the only walk
      pub fn graph(&self) -> Graph;
  }
  impl Graph {
      pub fn sources(&self, node: usize) -> &[usize];
      pub fn descendants(&self, from: &[usize]) -> Vec<usize>;
      pub fn ancestors(&self, from: usize) -> Vec<usize>;
      pub fn depths(&self) -> Option<Vec<usize>>;      // None: a cycle
  }
  ```
  Before, core/edit/layout.rs:22-46 (25 lines: `sources`, the recursive `depth`, the loop), and once more in core/compute.rs:331-347 and 427-446. In `plan`:
  ```rust
  // before
  let mut depths: HashMap<String, usize> = HashMap::new();
  fn depth(name: &str, inputs: &BTreeMap<String, Vec<String>>, depths: &mut HashMap<String, usize>) -> usize { /* 16 lines */ }
  let position: HashMap<&String, usize> = project.nodes().keys().enumerate().map(|(i, n)| (n, i)).collect();
  order.sort_by_key(|name| (depth(name, &inputs, &mut depths), position[name]));
  // after: the graph's indices are the file's order
  let depths = graph.depths().ok_or("the nodes depend on themselves")?;
  order.sort_by_key(|&node| (depths[node], node));
  ```
- Saves: about 100 lines, +-30 (300 replaced by about 200, of which `Graph` is 69 and the path types 60 in the sketch, formatted).
- For a C API: helps. "What depends on this" and "is this link allowed" are questions a caller asks; indices and flat arrays cross a C interface easily.
- Risks:
  - The order of `descendants` decides the names of duplicates. The sketch visits as today: users in the file's order, going down first. A test should compare both on every template.
  - A project with a cycle has depths today (the walk stops). `depths` gives `None`, so each caller has to say what it does; the interface must still show such a project.
  - `camera_init_of` (ui/model.rs:291-304) looks nearest first and has to stay a search by breadth (one more walk).
  - `project.links` leaves out links to missing nodes, `links_in` does not; the bug P11 is near.
- Effort: medium. `Change` (3) should use `Place` too, best at the same time.
- Verdict: do it

### 2. Statuses as types from the file to the screen
- Now: `Status` (core/status.rs:14) is only for reading. Writing and one of two readers use text: 46 quoted status names.
  - `ChunkStatus.status` and `.exec_mode` are `String` (core/compute.rs:104-118), set and compared at 459-461, 573-574, 581, 594-607, 792, 807-812, 850-855.
  - "Is this left as it is" twice, on text and on the enum: core/compute.rs:454-465 and 676-680.
  - `nodeStatus` is written key by key (core/compute.rs:160-191) and read key by key in three places: 194-204, 601-607, core/status.rs:52-79.
  - ui/recent.rs:665-719 has a second reader of a node's folder, 54 lines, all in text, giving `(String, String, usize, usize)`.
  - ui/tasks.rs:26-37 turns the enum back into the text.
  - `ChunkSetup` of three zeros means "not split" (core/evaluate.rs:1011-1031, core/compute.rs:206-212); core/evaluate.rs:839-843 works the same chunks out again and uses other zeros.
- Proposal:
  ```rust
  #[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
  #[serde(rename_all = "UPPERCASE", from = "String")]   // what is not known is None, as now
  pub enum Status { #[default] None, Submitted, Running, Error, Stopped, Killed, Success }
  pub enum ExecMode { None, Local, Extern }
  impl Status { pub fn is_left(self, options: Options) -> bool; pub fn name(self) -> &'static str; }

  /// The whole `nodeStatus` file, for reading and writing.
  #[derive(Serialize, Deserialize)] #[serde(rename_all = "camelCase")]
  pub struct NodeFile { /* fields in upstream's order, */ #[serde(flatten)] rest: Map<String, Value> }
  pub fn node_file(folder: &Path) -> NodeState;   // the file and the statuses of its chunks

  pub enum Chunks { One, Split { block_size: usize, full_size: usize, blocks: usize } }  // Option: not known yet
  impl Chunks { pub fn count(&self) -> usize; }
  ```
  Real call site, `Worker::run` (core/compute.rs:675-684):
  ```rust
  // before
  let status = node_status(Path::new(&node.internal_folder)).status;
  let leave = match status {
      Status::Success => !self.options.force,
      Status::Running => !self.options.force && !self.options.force_status,
      _ => false,
  };
  if self.options.part == Part::All && leave { done = index + 1; continue; }
  // after
  if self.options.part == Part::All && node_file(folder).chunks.iter().all(|c| c.is_left(self.options)) { done = index + 1; continue; }
  ```
- Saves: about 40 lines (about 155 replaced by about 115). Fairly sure.
- Bugs: P4 (`fail_node` passes `None` for the chunks and the reader guesses one: with `NodeFile` the failure is written into the file there is), P9 (`None` for "no count in the file" and zeros for "not split" are different values), P10 (`jobName` is a field that no file has: a struct shared with the writer would not have it). In part P6 and P5: the question is asked of each chunk, but the worker must also stop counting a node as done that it left while a chunk was still running; `is_left` should therefore answer with why (done, or running elsewhere), not with a `bool`, where that matters.
- For a C API: helps: a C enum, not text to compare.
- Risks: the files' bytes are read by upstream and by render farms, so the order of fields has to stay; compare files before and after. An unknown status must still read as `None`. The home page ranks statuses in another order than a node does (ui/recent.rs:702, core/status.rs:103), as upstream does in two places: only the reading is shared, the two orders stay.
- Effort: small to medium
- Verdict: do it, together with the fixes of P4 to P6, P9 and P10

### 3. The edits of a project as the engine's interface
- Now: `Change` (ui/history.rs:9-189, 19 operations, label and application) is the complete list of what can be done to a project, but it is in the interface. `cli` calls `Project`'s methods. Rules that go with it are also in the interface: `can_link` with its two helpers (ui/graph.rs:178-252, 75 lines), `next_version` (ui/app.rs:2022-2047), `below_graph` (2088-2098), sorting what is dropped (`import`, 824-932). `Project::connect` itself (core/edit.rs:496) checks neither types nor cycles.
  And 20 methods of `Project` (18 in core/edit.rs, 2 in clipboard.rs) take a `registry: &Registry`, though a program has only one; it makes many signatures six or seven lines long.
- Proposal: `core/change.rs` with `Change`, and a borrowed pair for the calls:
  ```rust
  /// A project being changed, with the node types it is made of.
  pub struct Editor<'a> { pub project: &'a mut Project, pub registry: &'a Registry }
  impl Editor<'_> {
      pub fn set(&mut self, node: &str, path: &str, value: Value) -> Result<(), Error>;
      pub fn can_connect(&self, from: &Place, to: &Place) -> bool;
      /// The nodes it made.
      pub fn apply(&mut self, change: &Change) -> Result<Vec<String>, Error>;
  }
  ```
  Real call site (core/edit.rs:322-337, as `changed` calls it):
  ```rust
  // before
  pub fn set(
      &mut self,
      registry: &Registry,
      node: &str,
      path: &str,
      value: Value,
  ) -> Result<(), Error> {
  ...
  self.set(registry, node, "useLocalBA", false.into())
  // after
  pub fn set(&mut self, node: &str, path: &str, value: Value) -> Result<(), Error> {
  ...
  self.set(node, "useLocalBA", false.into())
  ```
  In `Change`, `Set` is `SetAll` with one value, `Add` is `AddWith` without values, `RemoveFrom` and `DuplicateFrom` are `Remove` and `Duplicate` with `following: bool`: 19 become 15, with the labels made where the change is.
- Saves: about 60 lines (signatures 40 to 50, merged variants 25, less the struct). The 370 lines that move are neutral, but make ui/graph.rs and ui/app.rs smaller. Fairly sure.
- Bugs: I12 (`apply` says what it made, so nobody compares labels of the undo stack); I11 if a `Set` that joins is compared by its `Place`, not by a gesture counter.
- For a C API: helps most of all here. One function taking a change as JSON (`Change: Deserialize`) covers all edits, with undo labels.
- Risks: a borrow: `Editor` cannot be kept while the project is read; all uses are short. Tests use their own registries, so it must not become the global one.
- Effort: medium
- Verdict: do it

### 4. An evaluation, and a plan that says what it needs
- Now: `evaluate` gives `Vec<(String, Result<Node, Error>)>`. Searched linearly in 5 places (core/import.rs:188, core/compute.rs:668, 706, cli/compute.rs:148, 164) and turned into a map in 4 (core/compute.rs:361, 490; core/edit.rs:709, 878). What nodes need downloaded is worked out from it twice in the same 8 lines (ui/app.rs:1183-1190, cli/lib.rs:107-114). One click on Compute evaluates the whole project three times: in `plan`, for the downloads, in `Computation::start`, which takes 7 parameters.
- Proposal:
  ```rust
  pub struct Evaluation<'r> { names: IndexMap<String, Result<Node<'r>, Error>> }   // serde_json has indexmap already
  impl<'r> Evaluation<'r> { pub fn get(&self, name: &str) -> Option<&Result<Node<'r>, Error>>; pub fn node(&self, name: &str) -> Option<&Node<'r>>; }

  pub enum Targets { All, Nodes(Vec<String>) }
  pub struct Plan { nodes: Vec<String>, evaluation: Evaluation<'static>, pub needed: Vec<(&'static Download, Vec<String>)>, options: Options }
  ```
  Real call site, ui/app.rs:1166-1216:
  ```rust
  // before: plan(…5 arguments), evaluate again, filter, filter_map, needed_downloads, start(…7 arguments)
  // after
  let plan = compute::plan(&document.project, registry(), &document.context(), &targets, Options::default())?;
  if !plan.needed.is_empty() {
      self.downloads.ask(targets, plan.needed);
      return Ok(());
  }
  let computation = Computation::start(document.project.clone(), plan, self.sampling, sender);
  ```
- Saves: about 25 lines, and two evaluations at each start. Not very sure of the lines, sure of the evaluations.
- Bugs: I5: an empty list means "the whole graph" to `plan` and "asked for in the window" to the downloads (ui/downloading.rs:141, 199, 270, 317). With `Targets` and an enum for the question's purpose, neither can be taken for the other.
- For a C API: helps. `Evaluation<'static>` is an owned handle: `registry()` is static already, so no lifetime has to cross.
- Risks: `Worker::run` must still evaluate before every node, as files appear while it computes. After a download the context is another one: the plan is made again.
- Effort: small
- Verdict: do it

## Interface

### 5. Drawing helpers: text, menu entries, choices, hints
Four small functions in `ui/theme.rs`. Each is worth it by count.
- Now:
  - Text placed by its left middle: `painter.text(pos2(..), Align2::LEFT_CENTER, .., FontId::proportional(..), ..)` is 7 lines each time, 9 times in ui/home.rs (the calls around 308, 449, 550, 741, 763, 770, 807, 845, 1222); a laid out text centred by hand (`y - galley.size().y / 2.0`) 7 times over several lines in the same file. About 98 lines.
  - Menu entries: `if ui.add_enabled(cond, Button::new(icons::with(..))).tip(..).clicked() { ..; ui.close(); }`. 22 `add_enabled`, 22 `ui.close()`: 14 in ui/graph.rs:1021-1192, others in ui/inspector.rs:423-459, ui/home.rs:1167-1180, ui/tasks.rs:232-239. 9 or 10 lines each.
  - Choices in a `ComboBox` with a table or `match` of names: ui/view3d.rs:1551-1582 (two), ui/features.rs:1052-1085 with 1124-1138 (two), ui/viewer2d.rs:403-411 and ui/gallery.rs:97-105 (the same). About 90 lines.
  - `fn hint`, letter for letter the same in ui/docs.rs:161, command.rs:385, log.rs:268, statistics.rs:348, and written out in inspector.rs:70, viewer2d.rs:525, gallery.rs:122, app.rs:1582.
- Proposal:
  ```rust
  /// Text from `at` to the right, its middle at that height; how wide it is.
  pub fn text_at(painter: &Painter, at: Pos2, text: impl ToString, size: f32, color: Color32) -> f32;
  /// An entry of a menu, which it closes.
  pub fn entry(ui: &mut Ui, enabled: bool, icon: &str, text: &str, tip: &str) -> bool;
  /// A choice among named values; whether it changed.
  pub fn choice<T: PartialEq + Clone>(ui: &mut Ui, id: impl Hash, value: &mut T, all: &[(T, &str)]) -> Response;
  pub fn hint(ui: &mut Ui, text: &str);
  ```
  Real call site, ui/graph.rs:1048-1058:
  ```rust
  // before
  if ui
      .add_enabled(
          idle,
          egui::Button::new(icons::with(icons::PLAY_ARROW, "Compute")),
      )
      .tip("Compute the selected Node(s) and the nodes they need")
      .clicked()
  {
      actions.push(Action::Compute(names.clone()));
      ui.close();
  }
  // after
  if entry(ui, idle, icons::PLAY_ARROW, "Compute", "Compute the selected Node(s) and the nodes they need") {
      actions.push(Action::Compute(names.clone()));
  }
  ```
- Saves: text 50, menus 60, choices 45, hints 30: about 185 lines, +-40. The highest return for the least risk in this part.
- For a C API: neutral
- Risks: none for results. Compare screenshots of the home page (`screenshot` feature) before and after. `LEFT_CENTER` rounds as egui does, the galleys by hand do not: a text may move by a part of a pixel.
- Effort: small
- Verdict: do it

### 6. The project open is a value of its own
- Now: `Panels` (ui/app.rs:64-128) has 38 fields and `document: Option<Document>`. 11 times `.expect("a project")` (1478-1671), 13 times `let Some(document) = &self.document else { return; }`. `start` (414-431) sets 12 fields back by hand and misses the downloads that a computation waits for. `go_home` (1700-1707) is a flag because the project cannot be dropped where Home is asked for. Which node is shown is an index in `Panels.selected` and a list of names in `Canvas.selection`, kept alike by ui/graph.rs:316-322 and ui/app.rs:477-481, 582-587. The chunk shown is in four places: `Panels.chunk`, and `chunk` with a `select_chunk` in Log, Statistics and CommandLine.
- Proposal:
  ```rust
  enum Screen { Home(Home), Project(Box<Workspace>) }

  /// A project open, and all that is about it. Another project is another value.
  struct Workspace {
      document: Document, history: History, selection: Selection,
      canvas: Canvas, inspector: Inspector, log: Log, statistics: Statistics, views: Views,
      asking: Option<Asking>, importer: Importer, waiting: Option<Targets>, computing: Option<Computing>,
  }
  /// What outlives a project.
  struct Shared { images: Images, recent: Recent, downloads: Downloads, view3d: Option<View3d>, viewer2d: Viewer2d, sampling: Interval }

  /// The nodes selected, by name; the last is the one shown.
  struct Selection { nodes: Vec<String>, chunk: usize }
  ```
  Real call site, ui/app.rs:553-563:
  ```rust
  // before
  fn undo(&mut self) {
      if self.busy() { return; }
      let Some(document) = &self.document else { return; };
      if let Some(project) = self.history.undo(document.project.clone()) { self.replace(project); }
  }
  // after
  fn undo(&mut self) {
      if !self.busy() && let Some(project) = self.history.undo(self.document.project.clone()) {
          self.replace(project);
      }
  }
  ```
- Saves: about 55 lines (11 + 39 guards, 12 resets, 20 for the flag and the empty tab, less about 30). Fairly sure.
- Bugs: I6 cannot happen (what waits is dropped with its project; the downloads only say what arrived). I9: `Drag::Link(usize, ..)` holds an index over frames; with "no index is kept over frames" as the rule of `Selection`, a name that is gone is just not found.
- For a C API: neutral
- Risks: `TabViewer` needs both `Workspace` and `Shared` borrowed: a struct of the two references. The settings of the statistics' and log's views are lost with a project, as now.
- Effort: medium. It is also the first cut of app.rs; do it before the split.
- Verdict: do it

### 7. GPU: what the two renderers share
- Now: ui/view3d.rs and ui/canvas.rs both draw into a texture that egui shows, and write the same out:
  - uniform buffer with its bind group: view3d.rs:593-606, 942-958, canvas.rs:47-60; its layout: view3d.rs:576-590, canvas.rs:34-46
  - the target, made anew when the size changes, registered with egui, the old one freed: view3d.rs:177-182 and 1087-1127, canvas.rs:14-18 and 193-224
  - pipeline layouts: view3d.rs:607-616, 648-652, canvas.rs:61-65
  - uniforms written byte by byte: view3d.rs:1135-1147, 1150-1168, canvas.rs:155-159
  About 205 lines.
- Proposal: `ui/gpu.rs`:
  ```rust
  pub struct Uniform { buffer: wgpu::Buffer, pub bind: wgpu::BindGroup }
  impl Uniform {
      pub fn layout(device: &wgpu::Device, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayout;
      pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: u64) -> Self;
      pub fn write(&self, queue: &wgpu::Queue, words: &[u32]);     // f32::to_bits for floats
  }
  /// A texture drawn into and shown by egui, as large as asked for.
  pub struct Target { pub color: wgpu::TextureView, pub depth: Option<wgpu::TextureView>, pub id: egui::TextureId, size: [u32; 2] }
  impl Target {
      /// Whether it was made anew.
      pub fn fit(slot: &mut Option<Self>, rs: &RenderState, size: [u32; 2], kind: TargetKind) -> bool;
  }
  ```
  Real call site, ui/view3d.rs:942-958, 17 lines, becomes
  ```rust
  let uniform = Uniform::new(&self.rs.device, &self.pipelines.mesh_layout, MESH_UNIFORM_SIZE);
  ```
- Saves: about 65 lines, +-15.
- For a C API: neutral
- Risks: they differ on purpose in filter (linear, nearest) and depth: both are in `TargetKind`. `av-gpu` is CubeCL's and stays apart: egui's device and the viewer's render passes have nothing in common with it.
- Effort: small, as the first step of splitting view3d.rs
- Verdict: do it

### 8. One question at a time
- Now: `save_as`, `opening`, `pending`, `quit_computing`, `delete` in `Panels` and `question` in `Downloads` are six fields for "something is asked", all of which can be set at once. The answers are texts (`Some("save")`, ui/app.rs:745-764). Four hand-made modals with the same frame: ui/app.rs:726, 1320, 1349, ui/downloading.rs:197.
- Proposal:
  ```rust
  enum Asking { Unsaved(After), Saving { dialog: Dialog<PathBuf>, then: Option<After> }, Opening(Dialog<PathBuf>), QuitComputing, Delete(Vec<String>) }
  enum After { Open(PathBuf), Home, Close, Compute(Targets) }
  /// Asks; Escape is the last answer.
  fn ask<A: Copy>(ctx: &Context, title: &str, text: &str, hint: &str, answers: &[(&str, A)]) -> Option<A>;
  ```
  Real call site, ui/app.rs:1318-1346 (29 lines):
  ```rust
  // after
  Asking::QuitComputing => match ask(ctx, "Computation in Progress", "Nodes are being computed.",
      "Stop the computation and quit?", &[("Stop and Quit", true), ("Cancel", false)]) {
      Some(true) => { self.computing = None; ctx.send_viewport_cmd(ViewportCommand::Close); }
      Some(false) => self.asking = None,
      None => self.asking = Some(Asking::QuitComputing),
  },
  ```
- Saves: about 15 lines (three modals 68, the helper 28, the rest matched differently). Not the reason to do it.
- Bugs: I4: `After` lives in the question, so a question that ends without a save cannot leave it behind, and "stop the close whenever there are changes" needs no look at another field.
- For a C API: neutral
- Risks: the downloads' question, with a licence and a check box, is too different for `ask`; it keeps its own drawing.
- Effort: small, after 6
- Verdict: do it with the fix of I4

### 9. `Task<T>`: work on a thread that wakes the window
- Now: eight threads for work in ui/, in four ways. Channel, polled: dialogs.rs:42-74, importing.rs:82-127, downloading.rs:112-124 and 158-177, sfm_stats.rs:92-120, recent.rs:188-265. `Arc<Mutex<Option>>`: view3d.rs:168-175, 854-861, 907-923. `JoinHandle`: features.rs:588-602. A pool with a condition variable: images.rs:55-180. Three do not notice a thread that ended without an answer (view3d, sfm_stats, recent); that only happens in builds without `panic = "abort"`. features.rs:600 asks for a frame *before* its thread ends, so that frame may see it still running and no other need come (read, not reproduced; the spinner hides it while the information is shown).
- Proposal (in the sketch, compiled and tried with a thread that panics):
  ```rust
  pub struct Task<T>(mpsc::Receiver<T>);
  pub enum Poll<T> { Running, Done(T), Died }
  impl<T: Send + 'static> Task<T> {
      pub fn spawn(ctx: &Context, name: &str, work: impl FnOnce() -> T + Send + 'static) -> Self;   // repaints when dropped
      pub fn poll(&self) -> Poll<T>;
  }
  ```
  Real call site, ui/features.rs:588-602:
  ```rust
  // before
  if self.pending.as_ref().is_some_and(JoinHandle::is_finished) {
      let pending = self.pending.take().expect("pending");
      self.loaded = pending.join().ok().map(Arc::new);
  }
  // after
  if let Some(Poll::Done(loaded)) = self.pending.as_ref().map(Task::poll) {
      (self.pending, self.loaded) = (None, Some(Arc::new(loaded)));
  }
  ```
- Saves: about 40 lines in six of the eight.
- Bugs: the race above. I15 and I16 are not fixed by it: they need a counter in the key, and the file's time read before the file.
- For a C API: neutral
- Risks: images.rs (a pool, the latest request first) and recent.rs (many answers in one channel) should stay as they are.
- Effort: small
- Verdict: do it

### 10. Values kept per view as a shape, not a flag
- Now: `Attribute.keyable: bool` stands next to `kind: Type` (core/desc.rs), and whoever matches on `kind` has to think of it: core/edit.rs:129, 153; core/evaluate.rs:302, 516, 1151, 1196; core/process.rs:174-182; ui/inspector.rs:311; ui/shapes.rs:138, 166. One that thought of it wrongly is P1, the worst bug found.
- Proposal: a view of the description that has to be matched in full:
  ```rust
  pub enum Shape<'a> { PerKey(&'a Attribute), List(Option<&'a Attribute>), Group(&'a [Attribute]), One(Type) }
  impl Attribute { pub fn shape(&self) -> Shape<'_>; }
  ```
  `complete` (core/edit.rs:144-173) before: `match (desc.kind, value) { .., _ if desc.keyable => Ok(value_or_default(desc, None)), .. }`, which throws the value away. After: `match (desc.shape(), value) { (Shape::PerKey(_), Some(Value::Object(keys))) => keys.into_iter().map(..), .. }`: without that arm it does not compile, unless one writes `_`.
- Saves: nothing (+-10).
- For a C API: helps: a caller asks for the shape of an attribute once.
- Risks: the JSON descriptions stay as they are; `shape()` is only a method.
- Effort: small
- Verdict: worth trying, when P1 is fixed

### 11. Shortcuts and buttons as a table of commands
- Now: keys and what they do in ui/app.rs:1785-1845, the buttons for the same in 652-704, the palette's key twice (1722-1728, 1787-1791), the graph's keys and menu in ui/graph.rs:936-1006 and 1021-1192.
- Proposal: `enum Command` with a table (key, icon, tip, when it can be used) and one `run(Command)`.
- Saves: about 35 lines at best. For the graph's menu less: many entries have two forms ("From Here") or conditions of their own.
- For a C API: neutral
- Risks: another level to read through for 17 commands
- Effort: small to medium
- Verdict: not worth it by its lines; again a question if shortcuts are to be shown in menus or changed by the user

## For a C API

### 12. What stands in the way, in the engine
- **`panic = "abort"`** (Cargo.toml, release profile) holds for every crate of a build. A panic in the engine then ends the program that loaded the library, and `catch_unwind` at the border does nothing. The library needs a profile of its own that unwinds. In the engine, `Project::position` indexes a node that may be missing (core/edit.rs:654), `plan` indexes `evaluation[name]`.
- **Errors are text:** 77 `Result<_, String>` in this part, 39 `map_err(|e| e.to_string())`, 53 `map_err(|e| format!(..))`, 21 of them only to put the path before. `plan`, `import`, `process`, `downloads`, `plugins` have no error type; `edit`, `evaluate`, `project` have. For C: one `core::Error { kind, message }` with a few kinds (not found, not readable, not valid, cannot be computed, stopped), and a `trait At { fn at(self, path: &Path) -> Result<T, Error> }` for the 21. Neutral in lines; do it the same way as the `av-*` crates, not on its own.
- **State of the process:** `registry()`, `installed()`, `session()` are `static`, and `bundle::set_environment` sets variables of the process, which a library must not do in someone else's program. `Context` has `environment` already: it should carry these too. Read plugins once into `struct Engine { registry, plugins, environment }`, made by the caller; the programs make one in `main`. Neutral in lines, medium effort.
- **Good already:** `Project` is owned and has no lifetime; `Computation` is an owned handle that can be stopped, with events from a channel; `Node<'static>`.
- **Algorithms in the engine:** core/process.rs has about 315 lines that belong to `av-sfmdata` or `av-sfm`: the checks of an SfM (483-515), the filter of one (519-577), editing intrinsics (713-882), `flatten` and `apply_rig` (891-944). A C API for SfM data would want them without a project. Neutral in lines, small effort.
- Verdict: do the algorithms and the error type with the C API's first step; the profile before anything else of it

## The files to be split

**ui/app.rs (2,102).** After 3 and 6:
| New file | Owns | From |
| --- | --- | --- |
| app.rs | `App`, `Screen`, title, toolbar, status bar, keys, pace | 154-246, 1683-2020, 2057-2086 |
| workspace.rs | `Workspace`: document, history, selection, open, save, undo, what the tabs show | 392-633, 986-1131 |
| asking.rs | `Asking`, `After`, `ask` | 634-650, 707-800, 1317-1379 |
| computing.rs | `Computing`, start, poll, buttons, progress | 131-137, 1134-1316, 1381-1443, 2067-2086 |
| importing.rs (there) | sorting what is dropped, taking the result | 802-984 |
| tabs.rs | `TabViewer` | 1445-1681 |
| capture.rs (there) | the hooks for screenshots, 140 lines that ui/main.rs:172-236 calls one by one | 247-389 |
| core | `next_version`, `below_graph` | 2022-2047, 2088-2098 |

**ui/graph.rs (1,563).**
| New file | Owns | From |
| --- | --- | --- |
| graph.rs | `Canvas`, one frame: input, then drawing | 103-146, rest of 301-742 |
| graph/view.rs | `View { origin, zoom }` with `screen`, `graph`, `zoom_at`; where nodes, pins and curves are; what is under a point. The two closures for it are made anew at 352, 555, 1209, 1296, 1320, 1349, the curve of an edge at 1322-1335, 1350-1360, 1381-1388: about 30 lines fewer | 148-176, 1286-1402, 1464-1485, 1546-1563 |
| graph/gestures.rs | `Drag`, clicks, `Selection` | 75-88, 360-520 |
| graph/draw.rs | nodes, edges, pins, stripe | 555-742, 1372-1462 |
| graph/menus.rs | menus, keys, the menu of node types, search, colours | 744-1284, 1487-1543 |
| core | `can_link` | 178-252 |

**ui/view3d.rs (1,611).** Its seams are clean: files, GPU, camera, list.
| New file | Owns | From |
| --- | --- | --- |
| gpu.rs | see 7 | 576-606, 1087-1127, and canvas.rs |
| view3d/buffers.rs | from a scene to buffers and textures, on the reading thread; knows nothing of the view | 89-128, 147-166, 242-556 |
| view3d/pipelines.rs | `Pipelines`, `Spec`, `render` given target, camera and layers | 184-205, 573-773, 1129-1289 |
| view3d/orbit.rs | `Orbit { focus, yaw, pitch, distance }`: matrix, dragging, zoom, nearest camera; can be tested without a GPU | 558-570, 1036-1041, 1062-1085, 1291-1327, 1337-1362 |
| view3d.rs | layers, what is loading, list, toolbar, `ui` | the rest |

## Known bugs that a better type would have prevented
| Bug | By | How |
| --- | --- | --- |
| P1 | 10 | the arm for values per key has to be written |
| P4, P9, P10 | 2 | one struct for the file, no zeros for "not split" |
| I4 | 8 | what follows is part of the question |
| I5 | 4 | `Targets::All` is not an empty list |
| I6 | 6 | what waits belongs to its project |
| I9 | 6 | names, not indices, over frames |
| I12 | 3 | the change says what it made |
| P3 | [geometry](geometry.md) 10, [images](images-scenes.md) 3 | `write_whole`; places here: core/project.rs:64, ui/app.rs:615, cli/batch.rs:233, core/import.rs:197, core/process.rs:126, 639; those that do it already: core/compute.rs:126-146 (with a loop for Windows to keep), ui/recent.rs:340-343 |

Partly: P5 and P6 (see 2), P7 (a `NodeFile`-like struct for a node with `#[serde(flatten)]` for what is not known), I1 (`stored_uid` and the uid of now are both `String`; a name for each would show the wrong one being preferred, not forbid it), I10 (one parser of colours instead of ui/model.rs:643, ui/inspector.rs:656, ui/shapes.rs:229; the first two are safe).

No type helps with I2, I3, I7, I8, I13, I14.

## Looked at and not worth a proposal
- **Launching a program twice:** core/import.rs:188-217 and core/compute.rs:867-951. One function saves about 20 lines. Do it when either is touched: the import lacks `gstreamer::pass_on`.
- **A file read again when it changed:** ui/response.rs:104-118 and ui/statistics.rs:216-227 are alike; a `Reread<T>` saves 5 lines.
- **A typed view of a stored node** (`["nodeType"]` 13 times, the two sections named together 5 times and chosen between twice): a `const SECTIONS` and `fn node_type(&Value) -> &str` are enough. A struct for the whole node saves little, as edits need the raw JSON to keep what is not known.
- **The five corrections in `intrinsics_editing`** (core/process.rs:749-843): a helper `edit(log, label, slot, new)` saves 20 lines, in one file.
- **meshroom-cli:** the arguments `forceStatus` and `forceCompute` and the closure `value` are there twice (cli/batch.rs:26-28, 134-141; cli/compute.rs:15-17, 42-49). 15 lines. The option macro of [programs](programs.md) would take care of them.
- **tools/bundler:** in good shape. git is run in three ways (main.rs:339, linux.rs:173, licenses.rs:70), cargo in three (main.rs:236, 440, licenses.rs:159), and the platform is asked of the target's text in 15 places. A `Target` type reads better but saves nothing.
- **A trait for the tabs:** each `ui` takes other things. A common one would pass everything to all.
- **An `Attribute` builder or trait objects for the inspector's editors:** the `match` by type is the shortest form.

## Looks alike, should stay apart
- core/expr.rs and core/filter.rs: two small parsers of Python-like text. The first gives operands for `and` and `or`, as Python; the second is upstream's `SafeFilterParser` with chained comparisons and its own messages.
- `python::json` and `json_line`: two forms that upstream writes in different files, and that hashes depend on.
- The order of statuses for a node and for the home page (see 2).
- core/status.rs `chunk_file` and core/compute.rs `chunk_path`: one finds a file, the other says where to write. They should share the rule for the old name, not be one.
- ui/images.rs and `Task`: a pool with priorities is not a task.
- `Placement` (ui/overlay.rs) and the graph's `View`: one turns by Exif orientation, the other does not turn.
- The colours of statuses in ui/home.rs:78 and ui/theme.rs:136: other statuses and other colours, as upstream.

## Order
5 and 9 at any time. 1, then 3 (it uses `Place`). 2 with the fixes of P4 to P10. 4. Then 6, 8 and the split of app.rs; `View` and the split of graph.rs; 7 and the split of view3d.rs.

## Read
In full: all of crates/meshroom/src (35 files), crates/meshroom-core/src, crates/meshroom-cli/src, tools/bundler/src, the two build.rs. The list of bugs, first half in full, the rest by title.

## Not covered
- Tests (`tests/unit`), shaders (`*.wgsl`), node descriptions in JSON.
- crates/meshroom-plugin and meshroom-worker.
- Nothing was built or measured in the workspace. Only a sketch (path types, `Graph`, `Task`) was compiled, with rustc alone; the sketches with egui, wgpu and serde were not.
