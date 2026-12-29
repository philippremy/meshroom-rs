# Meshroom

A rewrite of [Meshroom](https://github.com/alicevision/Meshroom) in Rust, without Qt, in this repository. The rules in `CLAUDE.md` apply. Nothing is written yet besides a throwaway prototype; this is the analysis. Looked at on 2026-12-19.

## Reference

| What | Commit |
| --- | --- |
| Meshroom | `32a9247` (`develop`, 2026-12-18) |
| [QtAliceVision](https://github.com/alicevision/QtAliceVision) | `145b6c6` (2026-12-09), read but not built |
| AliceVision | the baseline's |

`baseline/meshroom.sh setup` fetches them and installs PySide6 into `tmp/meshroom`; `run` starts Meshroom on the baseline, `shots` saves screenshots.

The baseline has no Python bindings, so `baseline/meshroom_shim` stands in for the little that the sparse chain needs. Without QtAliceVision the 3D viewer, HDR and panorama viewing and the feature overlays are missing. With this, the photogrammetry template runs on Monstree `mini6` up to `SfMExpanding` (6 views, 9156 landmarks).

On an Apple M4 Pro with the six images: 2.5 to 3 s to start (24 s the first time), 0.6 to 0.7 GB peak memory for the Meshroom process alone, without QtAliceVision's viewers, 1.2 GB for PySide6 as pip installs it (more than a release ships).

## What it is made of

| Part | Lines | Holds |
| --- | --- | --- |
| `meshroom/core` | 19k Python | graph, attributes, `.mg` files, caches, chunks, running, submitters, plugins |
| `meshroom/ui` | 11k Python | the models behind the interface, undo, dock layout |
| QML | 35k | the interface |
| QtAliceVision | 24k C++, 1k GLSL | image, 3D and curve viewers |
| `bin` | | `meshroom_batch`, `meshroom_compute` and eight more tools |

## Requirements

### Interface

- **Home page:** templates by category, recent projects with their state, plugin manager.
- **Docking:** panels in splits and tabs, floating native windows, named workspaces that are saved.
- **Panels:** image gallery, 2D viewer, 3D viewer, graph editor, node editor, task manager, curve editor (upstream also has a script editor, which goes).
- **Graph editor:** pan and zoom, nodes with attribute pins and chunk status, curved edges, backdrops, selection, search, undo.
- **Node editor:** a control for each attribute type (also lists, groups, colours, shapes), and tabs for log, statistics, status, files, documentation and notes.
- **Large content:** logs, galleries, lists of thousands of rows. Only what is visible may be laid out.
- **Also:** live charts, a map of GPS positions, a timeline that plays image sequences, shapes edited on images.
- **System:** file dialogs, files dropped from outside (some 20 drop targets), clipboard, the native menu bar on macOS.

### GPU drawing

This is what rules frameworks out: our own drawing inside a panel, with other widgets on top.

| Viewer | Upstream draws |
| --- | --- |
| 3D (`meshViewer`, its own renderer on Qt's RHI) | meshes with PBR and wireframe, point sprites, instanced cameras, grid, axes, box gizmo, the image behind a camera view, depth maps; picking with Embree |
| 2D | float images with gain, gamma and channel selection, lens distortion on a grid, photometric stereo relighting, panoramas, feature and track overlays |
| Curves | lines and bands |

The 3D viewer loads meshes through Assimp and scenes through `sfmDataIO`, which `av-sfmdata` covers except for Alembic.

### Behaviour that has to match

- `.mg` projects and `.mgt` templates, including reading older versions.
- Cache folders, so that existing projects keep their results. Their names are a SHA-1 of Python's `str()` of the values, which we would have to reproduce.
- The command lines of the nodes, the chunking, and the status files in the cache, which render farms and `meshroom_compute` share.

## Python in the nodes

Node types are Python classes. AliceVision has 112:

| | Node types |
| --- | --- |
| Only declarative: inputs, outputs, command line | 65 |
| With lambdas, mostly to enable or compute an attribute | 39 |
| Running Python to compute (`process`, `processChunk`) | 11 |
| With other methods | 9 |
| With `onXChanged` callbacks | 2 |

The groups overlap. Two things reach beyond computing:

- **Chunk sizes** come from a few Python strategies that read `.sfm`, pair and JSON files, also for 7 of the declarative nodes. A declarative format needs them built in.
- **Importing images** calls `CameraInit`'s own methods, which write the viewpoints, run `aliceVision_cameraInit` and read back views and intrinsics. The interface depends on this. Built in `meshroom-core/src/import.rs`: the program runs on a copy of the node in a temporary folder, and its `.sfm` is read back as upstream's `readSfMData` does.

Plugins (mrSegmentation, those on MeshroomHub), submitters and the script editor are Python too.

| Option | For | Against |
| --- | --- | --- |
| **A.** Own declarative format with small expressions; AliceVision's nodes converted to it, their methods and chunk sizes rewritten in Rust | no Python | upstream's and third parties' nodes don't load |
| **B.** A, plus loading Python nodes through a helper process that uses an installed Python, if there is one | plugins keep working; Python is not shipped | a protocol to design and keep in step with upstream's `desc` API |
| **C.** Embed Python (PyO3) | full compatibility | Python is shipped again |

**Decided** (2026-12-19): A, for AliceVision's nodes. There is no script editor.

**Decided** (2026-12-27): plugins, in a format of our own without Python: a folder with node descriptions as ours and programs in any language, described in [plugins.md](plugins.md). Segmentation is the first and comes with Meshroom. Upstream's Python plugins still do not load; B could bring them later.

## GUI framework

Decided (2026-12-19): egui, with `eframe` and `egui_dock` as the first dependencies of `crates/meshroom`. Web views (Tauri, Dioxus desktop) and Qt bindings are excluded. Versions and licences are from crates.io; drawing and docking from the crates' sources.

| | Own GPU drawing | Docking | C and C++ pulled in | Notes |
| --- | --- | --- | --- | --- |
| **egui** 0.38 (immediate) | `egui-wgpu` callbacks, wgpu 30 | `egui_dock`: splits, tabs, floating windows inside the main window | none of its own | add-ons for charts, map and code editor; headless UI tests (`egui_kittest`) |
| **iced** 0.14 (retained) | `shader` widget, wgpu 27 | `pane_grid`: splits and dragging, no tabs; several native windows | none of its own | no release since 2025-12; few add-ons |
| **Slint** 1.19 (declarative, like QML) | import of wgpu textures behind an `unstable` feature | no widget among the standard ones | the optional Skia renderer | best for styling |
| **GPUI** 0.3 with `gpui-component` 1.0 (retained) | **no**: only video frames, only on macOS | yes | not looked at | ruled out by the drawing |

Licences: egui MIT or Apache-2.0, iced MIT, GPUI Apache-2.0. Slint is GPL-3.0, or royalty-free under its own terms, or paid:

- With GPL the code can stay MPL-2.0, but the program as shipped is GPL.
- The royalty-free licence is not an open source one. It covers desktop, mobile and web applications, asks for an attribution, and forbids distributing an application that exposes Slint's APIs, which would matter if plugins could ever add to the interface.

Freya, Xilem, Floem, Vizia and Makepad looked too young or too little used for an application of this size, going by versions and downloads; their sources were not read.

**Recommended: egui** (`eframe`), with our own renderer on `egui-wgpu`, and our own graph canvas. `egui-snarl`, the node graph crate, still needs egui 0.37.

What it costs:

- The visible interface is laid out again on every repaint. Long lists and the graph must skip what is off screen.
- No native floating panels from `egui_dock`: we build those on eframe's viewports (see below).
- The modern look is ours to make; the default theme looks like a tool.
- Layout is much simpler than QML's.
- Every release changes the API, and add-ons follow with a delay.

### Prototype

A throwaway program in `tmp/meshroom/proto` (not in git, about 1,300 lines), with its own workspace and lock file: `cargo run --release` there, after `meshroom.sh shots project … SfMExpanding`. It has a 3D panel reading Meshroom's `sfmExpanded.usda` through `av-sfmdata`, the photogrammetry template as a graph, a log of 200,000 lines, and a panel floated into a second native window.

Measured on an Apple M4 Pro, a 1512×820 window on a Retina screen, vsync off. Frame times are medians, with the 99th percentile in brackets.

| | 9,156 points, 18 nodes | 1 M points | 5 M points, 306 nodes |
| --- | --- | --- | --- |
| Start to first frame | 125–155 ms | 142 ms | 174–188 ms |
| Orbiting the cloud | 1.5 ms (6–8) | 4.3 ms (12) | 24 ms (39) |
| Peak resident memory | 240 MB | 274 MB | 424 MB |
| Peak memory footprint | 455 MB | 832 MB | 1.5 GB |

- Panning the graph and scrolling the log take about 1.5 ms a frame. All 306 nodes, zoomed out so far that no text is drawn: 3.3 ms.
- Building the interface takes about 0.6 ms of CPU a frame. Idle, with nothing changing, takes none.
- The binary is 19 MB, stripped. The first start of a newly built one took 0.46 s.
- Meshroom starts in 2.5 to 3 s with 0.6 to 0.7 GB resident. That is not like for like: the prototype does a small part of it.

What it showed:

- Our own pipelines draw into a texture with depth, which egui shows as an image with widgets over it. The same texture works in a second window.
- A native floating window is a second dock in a deferred viewport, and closing it docks its panels again. Tabs cannot be dragged from one window to the other: moving them is a command.
- `egui_dock` still makes its own windows inside the main window when a tab is dragged out. We would turn these off, or turn them into native windows (not tried).
- The API moves: `eframe` 0.38 already deprecates calls that compile.
- With 5 M points the time goes into our own pipeline on the GPU, which draws two triangles for each point; egui takes 0.4 ms of CPU in those frames. A real viewer needs fewer points on screen, not another framework.
- The 5 M points are 80 MB of data. Resident memory grows by about what the copies made to load them hold. The footprint, which also counts GPU allocations, grows by 1.1 GB: not explained.
- `ScrollArea::show_rows` trusts the row height it is given. Rows built as horizontal layouts were higher, and the last lines of the log could not be reached. No timing showed this: the interface needs tests that look at it (`egui_kittest`).

Not tried: meshes, picking, the 2D viewer, the node editor's controls, text input and Windows. The benchmark sets camera, graph and log positions directly, so mouse handling is untested.

Each crate is decided individually; `eframe` (with `egui-wgpu`), `egui_dock`, `rfd` (file dialogs; the XDG portal on Linux, no GTK) and `egui_plot` (charts) are approved. Still open: `walkers` (map), `egui_code_editor` and, on macOS only, `muda` (menu bar; on Linux it needs GTK, so there the menu is drawn by egui).

## Look

Keep: dark theme (window `#323437`, text `#c8c8c8`, highlight `#2a82da`), Material icons, the default arrangement (gallery, 2D, 3D above; graph and node editor below), node cards with a coloured status bar.

Modernise: one spacing and type scale, clearer hierarchy between panel, card and control, readable graph at any zoom, consistent toolbars in the viewers. To be shown as mock-ups before it is built.

Built (2026-12-19): upstream's Fusion look rather than egui's. `crates/meshroom/src/theme.rs` holds upstream's dark palette and Qt's light one, switched with Ctrl+Shift+P as upstream does. Colours upstream's QML derives (`Qt.lighter(base, 1.4)` for nodes, `window.darker(115)` for bars) are kept as PySide's `QColor` computes them, measured against upstream's screenshot. Controls are flat with 2-point corners and no shadows; toolbars are square strips along the bottom of the viewers; nodes have upstream's 3-pixel corners and soft shadow. The 3D view keeps upstream's fixed grey in both palettes. Icons are lowered by 0.14 of the font size, measured, so that they centre on capital letters (with egui's font and with San Francisco alike).

Text is in the system's own fonts (`crates/meshroom/src/fonts.rs`), read from their files with no new dependency: San Francisco and SF Mono on macOS (else Helvetica Neue and Menlo), Segoe UI Variable and Cascadia Mono on Windows (else Segoe UI and Consolas), and what `fc-match` gives for `sans-serif` and `monospace` elsewhere, so that no C library is linked (else DejaVu, else the likeliest file in the font folders). For characters these lack, `eframe` looks for another of the system's fonts. egui's bundled fonts (Ubuntu Light, Hack, Noto Emoji) are left out (`default_fonts`): they are under the UFL, OFL and Bitstream Vera licenses.

## In the repository

- `crates/meshroom-core` (no GUI: nodes, graph, files, running), `crates/meshroom` (the interface) and `crates/meshroom-cli` (`meshroom_batch` and `meshroom_compute`).
- A binary of its own, not part of `alicevision`: the programs must not carry the GUI.
- `default-members` in `Cargo.toml` is Meshroom, its worker and AliceVision, so `cargo build` builds these and `cargo run` starts Meshroom. To compute, it still has to be told where AliceVision is: `PATH` with Cargo's output folder, or `MESHROOM_PLUGINS_PATH` after `cargo bundler plugins`. The other plugins need `-p` or `--workspace`. For the port alone, `-p alicevision -p 'av-*'` is faster.
- The workspace still has one `Cargo.lock`. For the GUI's sake, update only with `cargo update -p`, and review any change to a crate the port uses: decoded pixels depend on `image`, and `ocio` is pinned.
- Meshroom runs AliceVision's programs as upstream does. It may read their files with `av-sfmdata` and `av-image`; nothing in `av-*` depends on it.

## meshroom-core

Reads and writes project files, follows links, and computes each node's cache ID, output paths, command lines and status in the cache. It does not run anything yet. It edits a graph as upstream's `UIGraph` does (`src/edit.rs`): setting, resetting and linking values, list items, adding, removing, duplicating and moving nodes, with upstream's unique names, places for copies and rules for what a removed link leaves; and saves it as upstream's file version 2.2, its node descriptions and output templates included.

- **Node descriptions** are the JSON files in `crates/meshroom-core/nodes`, one per AliceVision node and per ported node of Meshroom's own (`CopyFiles`, `InputFile`), written from upstream's Python by `baseline/meshroom.sh export`. Lambdas become expressions of a small Python-like language (`src/expr.rs`); what was not translated is listed in the node's file. Run the export again for a new upstream version; do not edit the files by hand.
- **Cache IDs** are the SHA-1 of Python's `str()` of values, so `src/python.rs` reproduces that, and the way `json.dump` writes files: saving an unchanged project gives the same bytes.
- **Checked against upstream**: `tests/all_nodes.rs` compares the ID and command of 336 nodes, all 112 types as added, changed and linked, and the shapes with values for two views, with what upstream computes (`baseline/meshroom.sh reference` records them). `tests/edits.rs` makes the edits of `baseline/meshroom.sh edits` (values, lists, nodes, links, outputs, duplicates) and compares the saved file, byte for byte, with the one upstream saves. `tests/upstream.rs` compares a project that upstream computed, command lines with their chunks included, if it is in `tmp/meshroom/projects/shots`.
- **Cost** (Apple M4 Pro, a graph of 338 nodes): 10 ms to evaluate and 14 MB peak resident memory, against 0.26 s and 69 MB for upstream to load it, neither counting start-up. Upstream also builds the objects its interface edits, so this is not like for like.

## meshroom

The interface: `cargo run --release -p meshroom -- PROJECT.mg`, or `-p PIPELINE` with `MESHROOM_PIPELINE_TEMPLATES_PATH` set, as upstream. It shows the images of a `CameraInit` in the gallery and the picked one in the 2D viewer, the last computed reconstruction in the 3D viewer, the graph with each node's status, a node's attributes, command line and documentation, and its log. As upstream's dock layout, the Task Manager is a tab beside the graph editor: upstream's table of the last computation (number, node, state, chunks done, exec mode, and a cell per chunk coloured by its status), a toolbar to stop and to open the node's folder, and "Open Folder" on a row's menu; clicking a chunk shows it in the Log, Statistics and Command Line tabs. The Documentation tab has upstream's facts of the node type (type, version, category, what it runs, how it is split), its documentation as Markdown (`egui_commonmark`) and, unlike upstream, its attributes with their descriptions. The Command Line tab shows each chunk's own command, picked by chunks labelled with the items they cover: the program, then one row per option with the attribute it comes from, the options that differ between chunks marked; a Shell view lays it out one option per line, and it copies one chunk's command or all of them. A node's Extra Arguments, in the node editor, are added to the end of each chunk's command, for options without an attribute: a port addition, kept in the project file as the node's `extraArguments` beside its sections, where upstream reads past it (and drops it when it saves). They are part of the node's uid only when there are any, so a node without them keeps upstream's folder; the editor tells when one repeats an option the node gives already, which the programs refuse, and the Command Line tab marks them. Images are imported as upstream does: Import Images (Ctrl+I, the button beside Open) or files dropped on the window. Images go to the gallery's `CameraInit`, or to a new one when dropped on the graph editor or when there is none; videos to a new `KeyframeSelection`; one panorama XML file to the `PanoramaInit` nodes; a project or template is opened. `CameraInit`'s program runs on a thread, and its views and intrinsics are set as one change, which can be undone. On mini6 the result matches what upstream's Meshroom stored, except the view and intrinsic IDs (the port's IDs are its own) and the metadata keys OpenImageIO adds. Double-clicking a node shows its image outputs in the 2D viewer and its SfMData in 3D; clicking a camera in 3D picks its image; the arrow keys step through the images. Over the image, the features button shows upstream's features overlay: features as points, squares or oriented squares, the matches, the landmarks where their cameras see them with the error to their features, and the tracks through the frames, between features or between landmarks ("Display 3D Tracks"), with upstream's settings (scale filter, display modes, contiguous and inliers filters, end markers, time window) and its counts of features, matches and landmarks. As upstream, they come from the last computed feature, match, track and SfM nodes after the gallery's `CameraInit`, or from the node last opened, and are read in the background with the port's own readers. The shapes of the selected node, from its shape attributes and shape files, are drawn too. Both are turned with the image by its Exif orientation, as features and shapes are in the file's pixels. The features overlay, hundreds of thousands of vertices, is drawn by its own wgpu pipeline into a texture only when it changes, as the 3D viewer is: handing it to egui for every frame cost about 400 MB of memory that the allocator kept, against about 80 MB this way on Monstree. Under the 2D viewer, upstream's sequence player steps through the images in the gallery's order (previous, next, frame number, play and pause, a timeline, frames per second, repeat), waiting for each image to be read and reading the next ahead; the info button shows the image's metadata over it, grouped and searchable as upstream's, with exposure, aperture, ISO and GPS. Two buttons beside it show upstream's StructureFromMotion statistics of the SfM node the overlay uses, as `egui_plot` charts: those of the picked view (its reprojection errors, observation lengths and scales, against all views averaged over the cameras) and those of every view in the order of their ids (box statistics of residuals and observation lengths, landmarks and tracks per view). They are worked out by `av-sfm/src/statistics.rs`, upstream's `sfmStatistics`, on a thread; the SfMData and tracks are kept while only the view changes. On Monstree `mini6`, its reprojection errors equal a separate implementation of upstream's formulas on upstream's `sfm.sfm` to 13 digits, and its observation lengths upstream's log; upstream's own logged residual RMSE for that run is 0.6 % lower than its saved file gives, for a reason not found. A third button draws the camera response function of the active `LdrToHdrCalibration` for the picked view's camera, from its CSV file. The Statistics tab, beside the log, draws the CPU, memory and GPU use of the selected node's chunk from its `.statistics` file, read again when it changes. A project file can be dropped on the window; F5 reads it and the cache again (only the cache when it has unsaved changes), F shows the whole graph.

The graph is edited with upstream's gestures: a box selects (Shift adds, Ctrl takes away), Ctrl and Shift clicks add to the selection, dragging a node moves the selection, dragging from an output pin, or an input's right pin, to an input links them where upstream allows it (same type, a choice from its values' type, groups alike, no cycle); the middle button or Alt pans. A right click on a node gives upstream's Open Folder, Disconnect, Duplicate and Remove (each also "From Here"), on an edge Remove Edge, on the graph the node types; Tab gives them at the pointer, with a search. Delete or Backspace removes, D duplicates (Alt: from here), X disconnects. The node editor edits inputs that are not linked: check boxes, sliders for numbers with a range, fields, choices, colours, list items added and removed, and a menu to copy, reset or unlink; and the notes (label, colour, comment). Each change can be undone (Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y, and the toolbar, with upstream's labels); a slider dragged is one change. Ctrl+O opens a project, Ctrl+S saves, Ctrl+Shift+S saves as and Ctrl+Alt+S saves a new version (`scene1.mg` after `scene.mg`), as upstream, in the system's file dialogs; a path in the node editor can be chosen in one too, which upstream does not offer; the title has a star while there are unsaved changes, and closing, or opening another project, asks first, as upstream.

- **Frames** are drawn at most 60 times a second, 30 while computing. egui draws the whole window for each mouse move, and the GPU's load follows the frame rate: on an M4 Pro with the shots project and its SfM in the 3D viewer, drawing continuously kept the GPU 22 % busy at 120 frames a second (the display's rate), 13 % at 60 and 7 % at 30, against 0.6 % idle. The 3D scene and the large overlays are drawn into textures only when they change, so they add little; with every panel empty, frames still cost 16 % at 120.
- **The title bar** is the toolbar on macOS (`src/titlebar.rs`): the interface is drawn behind a transparent one, and an empty `NSToolbar` (`objc2-app-kit`) gives it the native height, with the window's buttons centred in it. On the home page the buttons for an empty project and to open one are in it. Free places move the window, and zoom it with a double click, whatever System Settings says a double click does. In full screen there is no title bar, and the toolbar is as elsewhere.
- **Panels** are `egui_dock` tabs in upstream's arrangement: gallery, 2D and 3D viewers above, the graph editor and node editor below.
- **Images** are read on three threads of their own, turned as their metadata says, and kept: 1500 thumbnails and 4 full images, the least recently shown dropped first. EXR images are shown as sRGB, clamped.
- **Camera RAW**: a thumbnail is of the picture the camera stored in the file, where there is one; the 2D viewer shows the developed image, as the programs read it.
- **Icons** are upstream's Material Icons font, built into the program (Apache License 2.0, `crates/meshroom/assets`), with the icon upstream gives each control.
- **The 3D viewer** has upstream's grey background and draws with its own wgpu pipelines into a texture, only when something changed, and reads SfMData with `av-sfmdata` and meshes with `av-mesh` on a thread of its own. A mesh with colours (textures, colours of its points or materials; OBJ, glTF, GLB, FBX and PLY) is drawn "Textured": a photo's texture without light, as the photo has its own, plain materials with. Textures may be as large as the GPU allows; those of one mesh are made smaller beyond 2 GB, with their mipmaps.
- **The graph** follows upstream's rules for which attributes have a pin, and draws an edge dashed where a value is passed on from another node's input.
- **A project is evaluated when opened** and after each change, not while drawing. Undo keeps whole copies of the project file's tree, which is small next to the images.
- **Cost** (Apple M4 Pro, the 17-node project with 8 nodes computed): first frame 0.1 s after start (0.4 s the first time), a 17 MB program. Peak resident memory was 130 MB without the viewers and is 530 MB with them, most of it the six 12-megapixel images being decoded at once for their thumbnails. Nothing is drawn while nothing happens: in 50 s, frames only at the start and while the pointer was over the window. Upstream takes 2.5 to 3 s and 0.6 to 0.7 GB for the same project, but also shows the images.
- **Packages**: `cargo bundler macos`, `cargo bundler windows` and `cargo bundler linux` (an alias for `tools/bundler`, a workspace of its own, as `apple-codesign`'s xz library cannot share a lock file with CubeCL's) build the release executables and put the package in `tmp/bundle`. No upstream installation is needed. What upstream keeps in its repository is copied from the commit the baseline pins: the templates (their node versions have to match `meshroom-core/nodes`) and the licences in `tools/bundler/data`, and `config.ocio` with its `luts` in `plugins/alicevision/data`. AliceVision, the segmentation and the scene preview are [plugins](plugins.md), each with its own library, data and licences; Meshroom's own data is the templates. `cameraSensors.db`, listed in `plugins/alicevision/bundle.json`, is downloaded once into `tmp/bundle/downloads` from upstream's [sensordb](https://github.com/alicevision/sensordb) repository, from a pinned commit and checked against its SHA-256 (upstream's build takes the latest instead). The vocabulary tree is never bundled: Meshroom downloads it. On macOS the About window shows Meshroom's version and, in brackets, the number of commits and the one built (`CFBundleVersion`, such as `139-4534ad9`, with `-dirty` for uncommitted changes); macOS takes the copy with the highest number for the newest. cargo-packager, used as a library, assembles the package; the helper adds what it does not do. Meshroom finds the templates and plugins at start (`src/bundle.rs`), and AliceVision's `plugin.json` sets `ALICEVISION_SENSOR_DB` and `ALICEVISION_OCIO`, unless they are set already. The layout is made for Linux too, but nothing packages it there yet.
  - **macOS**, `Meshroom.app` (174 MB, 92 of them the segmentation plugin and 52 AliceVision): `Contents/MacOS/Meshroom`, `Contents/Helpers/MeshroomWorker`, `Contents/PlugIns/AliceVision.bundle`, `ImageSegmentation.bundle`, `DepthEstimation.bundle`, `DepthMapFilling.bundle` and `ScenePreview.bundle` (not in the sizes yet), and Meshroom's own data in `Contents/Resources`. A bundle with an upstream installation (`Resources/aliceVision/share/…`) and its programs in `Contents/MacOS` is read too, with `ALICEVISION_ROOT`. The icon is `bundle/Meshroom.icon` (Icon Composer), compiled once into `bundle/macos` (`Assets.car`, `Meshroom.icns`), and that of nightly builds into `bundle/macos-nightly`, with `cargo bundler icons`, so that bundles need no Xcode. Signed with `apple-codesign`, on any host: ad hoc, or with `--p12` (password in `MESHROOM_P12_PASSWORD`), the hardened runtime for every executable and library, and a time stamp. Only the worker may load libraries that others signed (`disable-library-validation`), for plugins that users install. Apple's `codesign --verify --strict --deep` accepts it.
  - **Windows**, an NSIS installer, for every user, in `C:\Program Files\Meshroom` by default (it asks for administrator rights; installed for the current user only, it could not write there): `Meshroom.exe`, `MeshroomWorker.exe`, and next to them `templates`, `licenses` and `plugins`. On macOS or Linux it builds for `x86_64-pc-windows-gnullvm` with [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) on `PATH` and `makensis` (`brew install makensis`); the executables need only Windows' own DLLs. `bundle/windows/Meshroom.ico`, when there, is the installer's icon and is put in `Meshroom.exe` by `build.rs` (`embed-resource`), which also gives it to the window. An earlier layout, without the worker, was installed, upgraded over and uninstalled under Wine (CrossOver); this one was not built yet. Meshroom's window itself was not tried there. A release `Meshroom.exe` is a window program (`windows_subsystem`), so it opens no console and its own log goes nowhere; it starts the worker, a console program, with `CREATE_NO_WINDOW` (`meshroom_core::compute::program`), as otherwise each would open a console. The installer and `Meshroom.exe` are not signed.
  - **Linux**, a `.deb`, an `.rpm`, a `.flatpak` and a `.tar.gz` with the same files, for the machine they are built on (x86-64 or arm64). `usr/lib/meshroom` has `meshroom`, `MeshroomWorker`, `templates`, `plugins` and `licenses`, and `usr/bin/meshroom` is a link to it, so the archive works in any folder.
    - **Which systems**: a program needs the glibc it was built with, or a later one. They are built in a container with AlmaLinux 9 (`tools/bundler/linux/Containerfile` has the commands), whose glibc is 2.34, and the bundler refuses programs that need a later one. A static musl is no way out: it cannot load Vulkan, the window system or plugins.
    - **Dependencies**: `readelf` says what the programs are linked with (`linux/elf.rs`); a library whose Debian package is not known is an error. What is loaded while Meshroom runs, Vulkan's loader and the libraries of X11 and Wayland, is a list in `linux.rs`: extend it with what does so. The `.rpm` names library files, as Fedora and openSUSE call their packages differently. Graphics drivers, the portal for file dialogs, GStreamer and libheif are only recommended.
    - **Flatpak** (`linux/flatpak.rs`): the same files on Freedesktop's runtime, which Flatpak gets from Flathub; made with `flatpak` alone, without `flatpak-builder` or the SDK. Only for our own downloads: Flathub takes no manifests written with AI. The sandbox has the user's files, as projects name photos by path, the network and the GPU, but may not start programs outside of it. So `ScenePreview` cannot draw meshes with Blender until the user allows it with `flatpak override --user --talk-name=org.freedesktop.Flatpak <identifier>`, which it says; then it finds the system's Blender or Flathub's. Settings and downloads are in `~/.var/app/<identifier>`, apart from those of the other packages. Such a file is not updated by Flatpak. The runtime's version is raised once a year.
    - **Archive**: for distributions without a package. Its `install.sh` (`crates/meshroom/bundle/linux/install.sh`, plain `sh`) installs to `~/.local`, or `/usr/local` for root, or where the user says, and can add the programs' folder to `PATH`. A list of what it installed, `lib/meshroom/installed-files`, is all that `uninstall.sh` next to it deletes, after checking every line. `/` is refused; places of the package manager, and replacing files it did not install, need the phrase "DO AS I SAY". Try changes to it in a container only.
    - **Desktop**: `crates/meshroom/bundle/linux` has the launcher, the icons, the type of `.mg` files, the entry for software centers and the manual page. The window's `app_id` (`APP_ID` in `main.rs`) has to stay the launcher's name, or desktops show neither its name nor its icon. The packages run no scripts: distributions update their caches by themselves.
    - **Versions**: `2026.1.0-develop` at commit 139 is `2026.1.0~develop139.4534ad9`, which package managers take for older than `2026.1.0`. All files have the commit's time.
    - **Tried** in containers: installed, and the programs of all plugins started, on Ubuntu 22.04 and 26.04, Debian 12 and 13, Fedora 45, AlmaLinux 9, openSUSE Leap 15.6 and Tumbleweed. On Debian 13, with Mesa's software Vulkan, the window opened under X11 and Wayland, a project from its launcher, and the color calibration was computed. `lintian`, `desktop-file-validate` and `appstreamcli` find nothing; `rpmlint` only that each plugin has its own copy of the licenses, and how OpenSSL's ciphers are set.
  - **Nightly builds**, `--nightly` with each of the three, can be installed next to a release, as all their names differ (`tools/bundler/src/edition.rs`): `Meshroom Nightly.app` with `MeshroomNightly` in it; an installer `MeshroomNightly_….exe` for `Meshroom Nightly.exe` in a folder, with shortcuts and an entry for uninstalling, of that name; the packages and the command `meshroom-nightly`. The identifier ends in `-nightly`, and the icon is `MeshroomNightly.icon` or `.svg`. Meshroom's Cargo feature `nightly` sets what is compiled in: the windows' name, icon and `app_id`. Both share the settings (recent projects) and the downloads, so large files are there once.
    - The Cargo profile `nightly` (`--profile nightly`, which `--nightly` does not set) has thin LTO and 16 codegen units, and is otherwise as `release`: for the runners, on which the release's fat LTO takes long.
    - Newer builds are told by the number of commits, so a clone for building has to have all of them; the bundler warns if not.
  - **Legacy**, `cargo bundler alicevision [--target …]`: AliceVision alone, to put in the place of upstream's: `bin/aliceVision_<name>`, links to one executable, and `share/aliceVision`. For Windows they are hard links, as symbolic ones need administrator rights or Developer Mode; an archive that does not keep those has each program in full.
- **Downloads**: what is too large to ship is downloaded when wanted (`meshroom-core/src/downloads.rs`), the vocabulary tree from the commit upstream's build pins and what [plugins](plugins.md) ask for, checked against its SHA-256, with `ureq` over the system's TLS (Security.framework on macOS) and `sha2`. One that is cut off goes on where it stopped, at the latest after five minutes on one connection; IPv4 is tried first, as ModelScope's servers for IPv6 were ten times slower here. Files go to `~/Library/Application Support/AliceVision/Meshroom/Downloads` (`%LOCALAPPDATA%` on Windows, `$XDG_DATA_HOME` elsewhere; `MESHROOM_DOWNLOADS` chooses another folder), and fill their variable, `ALICEVISION_VOCTREE`, when the environment does not set it. The Downloads window (the toolbar's last button, or Downloads on the home page) downloads, stops and removes them, and lists the plugins with the nodes they compute, those from Meshroom's package marked as built-in. It is a window of the system's own: on macOS a utility panel with the small title bar, over the main window, hidden while another application is active. winit 0.30 makes no panels, so its window class is given an `alloc` that returns one for this window (`src/titlebar.rs`); were winit to change, it would be an ordinary window. Also, computing a node whose command still holds `${ALICEVISION_VOCTREE}` asks first, downloads, then computes. On Windows, GStreamer can be downloaded as well (`meshroom-core/src/gstreamer.rs`), and is asked for when a node is to read a video whose first frame Media Foundation cannot decode: from the GStreamer project's packages on PyPI (107 MB), 59 files (42 MB) are taken, with the `zip` crate, and the programs get their folder as `ALICEVISION_GSTREAMER`. Only command lines change: cache IDs are worked out from the values as written. 266 MB in 50 s here.
- **Telemetry**: the port's programs report to Meshroom while they run, progress, resource use and log, over a loopback connection, and write the statistics file themselves; others are sampled from outside, as upstream does (see [design.md](design.md#telemetry)). The toolbar shows the running node's percentage and step; the line under it, the Task Manager's cells and a bar on the node in the graph fill as far as it is; the Log tab lists the program's steps with their counts and times, also later, from the statistics file (`src/chunks.rs`, with the pills that the Log, Statistics and Command Line tabs pick a chunk with); the Log tab shows the records a program sends while the computation goes on (marked "live"), and the log file once it is over, which also has what is no record, such as why a program crashed; the Statistics tab chooses the sampling interval (Auto, as upstream, or 0.5 to 30 s), for running programs too, and places readings by their times.
- **Checking it by eye**: build with `--features screenshot` and set `MESHROOM_SCREENSHOT=picture.png` (see `src/capture.rs`).

- **Nodes are copied as upstream's text**, a project file with only those nodes, so they can be pasted into another project, also between upstream and the port. Links to nodes left behind are dropped. A paste goes to the pointer, or from the menu to where that was opened.
- **Arranging**: Auto-Layout (the toolbar) gives each depth a column, as upstream, but with the nodes' real heights and ordered by what they are linked to, and lays out only the selected nodes if there are several. Shift+H and Shift+V align them; upstream's vertical alignment puts nodes of a row on each other, the port's moves them down.
- **More of upstream's gestures**: Alt and a click selects a node and what follows it (Shift adds) or removes an edge; Ctrl+Alt (Cmd+Option on macOS) and a drag cuts the edges the line crosses; C opens the colours. Ctrl+F, a port addition, goes to the search, where Enter and Shift+Enter select the next and the previous node.
- **Tested** without a window: `src/graph.rs` gives the editor the events of a mouse and a keyboard, and `meshroom-core/tests/edits.rs` compares what is saved, and the clipboard's text, with upstream's (`baseline/meshroom_edits.py`).

## Command line

`crates/meshroom-cli` has upstream's `meshroom_batch`, which makes a project from a pipeline and photos and computes it, and `meshroom_compute`, which computes a saved one, with upstream's options. Two programs of 9 to 14 MB (with RAW support) without the interface, next to Meshroom in its packages; on Linux also in `usr/bin`, those of a nightly build as `meshroom-nightly_batch` and `meshroom-nightly_compute`.

- **Checked against upstream** (3.4.0, four photos, computing off): the saved project is the same byte for byte but for the version of `CameraInit`, for templates by name in any case, `-i` by node and with several paths, `-I` with `-i`, `-o` by node and attribute, `--paramOverrides`, `--overrides`, `--setInvalidationString` and `--overrideCacheDir`. Wrong nodes, pipelines and folders are refused by both.
- **Deliberately different**: `-I` works without `-i`, output folders are stored absolute, a folder that does not exist is named, and `-i a -i b` takes both. `--node` says which nodes have to be computed first. When a node fails, the end of its log is shown.
- **Downloads**: what a node needs and is not there, such as the vocabulary tree, is an error that says so; `--download` gets it, with `--acceptLicenses` where there is one to agree to.
- **Render farms**: `--node N --iteration I --extern` computes one chunk and leaves the node's status file to the others, but only another program can submit such tasks.
- What the window shares with it is in `meshroom-core`: `bundle.rs` (where a package keeps its data), `templates.rs`, and which downloads are needed (`plugins.rs`).

## Seen in upstream

- `meshroom_batch` ignores `--inputRecursive` unless `--input` is given too; the port does not.
- INSTALL.md says the file variables such as `ALICEVISION_SENSOR_DB` default to `{ALICEVISION_ROOT}/share/aliceVision`. They are only filled in from a packaged release's own folder: run from source, `cameraInit` gets `${ALICEVISION_SENSOR_DB}` unexpanded and fails.
- The statistics tab shows "4MHz" for the CPU on Apple silicon.
- `stats.py` keeps `nvidia-smi`'s GPU readings as text (`"8192"`); the port's statistics tab reads numbers written as text.

## Not looked at yet

Submitters and the local farm, installing plugins from a catalogue, the shape editor, and how QtAliceVision's viewers behave when used, since it was not built.
