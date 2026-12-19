# Meshroom

A rewrite of [Meshroom](https://github.com/alicevision/Meshroom) in Rust, without Qt, in this repository. The rules in `CLAUDE.md` apply. Nothing is written yet; this is the analysis. Looked at on 2026-12-19.

## Reference

| What | Commit |
| --- | --- |
| Meshroom | `32a9247` (`develop`, 2026-12-18) |
| [QtAliceVision](https://github.com/alicevision/QtAliceVision) | `145b6c6` (2026-12-09), read but not built |
| AliceVision | the baseline's |

`baseline/meshroom.sh setup` fetches them and installs PySide6 into `tmp/meshroom`; `run` starts Meshroom on the baseline, `shots` saves screenshots.

The baseline has no Python bindings, so `baseline/meshroom_shim` stands in for the little that the sparse chain needs. Without QtAliceVision the 3D viewer, HDR and panorama viewing and the feature overlays are missing. With this, the photogrammetry template runs on Monstree `mini6` up to `SfMExpanding` (6 views, 9156 landmarks).

On an Apple M4 Pro with the six images: 2.5 to 3 s to start (24 s the first time), 0.6 to 0.7 GB peak memory for the Meshroom process alone, 1.2 GB for PySide6 as pip installs it (more than a release ships).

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
- **Panels:** image gallery, 2D viewer, 3D viewer, graph editor, node editor, task manager, script editor, curve editor.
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

Node types are Python classes. AliceVision's 116:

| | Node types |
| --- | --- |
| Only declarative: inputs, outputs, command line | 65 |
| With lambdas, mostly to enable or compute an attribute | 39 |
| Running Python to compute (`process`, `processChunk`) | 11 |
| With `onXChanged` callbacks | 2 |

The groups overlap. Plugins (mrSegmentation, those on MeshroomHub), submitters and the script editor are Python too.

| Option | For | Against |
| --- | --- | --- |
| **A.** Own declarative format with small expressions; AliceVision's nodes converted to it, the 11 computing ones rewritten in Rust | no Python | upstream's and third parties' nodes don't load |
| **B.** A, plus loading Python nodes through a helper process that uses an installed Python, if there is one | plugins keep working; Python is not shipped | a protocol to design and keep in step with upstream's `desc` API |
| **C.** Embed Python (PyO3) | full compatibility | Python is shipped again |

Recommended: A first, designed so that B can be added. Not decided. The script editor exists only with B or C.

## GUI framework

Not decided. Web views (Tauri, Dioxus desktop) and Qt bindings are excluded. Versions and licences are from crates.io, the GPU drawing from the crates' sources.

| | Own GPU drawing | Docking | Licence | Notes |
| --- | --- | --- | --- | --- |
| **egui** 0.38 (immediate) | `egui-wgpu` callbacks, wgpu 30 | `egui_dock`: splits, tabs, floating windows inside the main window | MIT/Apache | add-ons exist for charts, map and code editor; headless UI tests (`egui_kittest`) |
| **iced** 0.14 (retained) | `shader` widget, wgpu 27 | splits only | MIT | no release since 2025-12; few add-ons |
| **Slint** 1.19 (declarative, like QML) | import of wgpu textures behind an `unstable` feature | none | GPL, or royalty-free with attribution | best for styling |
| **GPUI** 0.3 with `gpui-component` 1.0 (retained) | **no**: only video frames, only on macOS | yes | Apache | ruled out by the drawing |

Freya, Xilem, Floem, Vizia and Makepad are too young or too little used for an application of this size.

**Recommended: egui** (`eframe`), with our own renderer on `egui-wgpu`, and our own graph canvas. `egui-snarl`, the node graph crate, still needs egui 0.37.

What it costs:

- The visible interface is laid out again on every repaint. Long lists and the graph must skip what is off screen.
- No native floating panels from `egui_dock`: we build those on eframe's viewports, and dragging a tab from one window to another may not be possible.
- The modern look is ours to make; the default theme looks like a tool.
- Layout is much simpler than QML's.
- Every release changes the API, and add-ons follow with a delay.

These are judgements from reading; no prototype has been built. Before committing: a throwaway program in `tmp/` with the point cloud of `mini6` in a docked panel, a second native window, the photogrammetry graph and a long log, measured for start time, memory and frame time.

Each crate is decided individually. Candidates besides `eframe` and `egui-wgpu`: `egui_dock` or `egui_tiles`, `egui_plot`, `walkers` (map), `egui_code_editor`, `rfd` (dialogs), `muda` (menu bar).

## Look

Keep: dark theme (window `#323437`, text `#c8c8c8`, highlight `#2a82da`), Material icons, the default arrangement (gallery, 2D, 3D above; graph and node editor below), node cards with a coloured status bar.

Modernise: one spacing and type scale, clearer hierarchy between panel, card and control, readable graph at any zoom, consistent toolbars in the viewers. To be shown as mock-ups before it is built.

## In the repository

- `crates/meshroom-core` (no GUI: nodes, graph, files, running; also the command line tools) and `crates/meshroom` (the interface).
- A binary of its own, not part of `alicevision`: the programs must not carry the GUI.
- `default-members` in `Cargo.toml` leaves both out, so that `cargo build` and the comparison scripts stay as fast as now.
- Meshroom runs AliceVision's programs as upstream does. It may read their files with `av-sfmdata` and `av-image`; nothing in `av-*` depends on it.

## Seen in upstream

- Run from source, `ALICEVISION_SENSOR_DB` and the other file variables are not filled in from `ALICEVISION_ROOT`, and `cameraInit` fails. Only packaged releases set them.
- The statistics tab shows "4MHz" for the CPU on Apple silicon.

## Not looked at yet

Submitters and the local farm, the plugin installer, the shape editor, and how QtAliceVision's viewers behave when used, since it was not built.
