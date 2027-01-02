# Better abstractions

Where the code could be shorter or safer with another structure, and what a C API needs. These are proposals: nothing of it is built. All of `crates/`, `plugins/` and `tools/bundler` was read (138,900 lines of source). The [short version](../../abstraction.md) is for people.

| Part | Page | Lines fewer |
| --- | --- | --- |
| Programs, command line, plugins' programs | [programs.md](programs.md) | 2,600 |
| Images, video, scenes, HDR, panoramas | [images-scenes.md](images-scenes.md) | 890 |
| Geometry, features, matching, structure from motion, calibration | [geometry.md](geometry.md) | 650 |
| Meshroom: engine, interface, command line, bundler | [meshroom.md](meshroom.md) | 500 |
| Depth maps, meshes, GPU, neural plugins | [dense-gpu.md](dense-gpu.md) | 350 |
| Counted in two parts | | -220 |
| **Together** | | **about 4,700** |

These are estimates from counted lines, for what is marked "do it". Line numbers are those of the code when this page was written. Numbers of bugs (P1, I4) are those of the list of known bugs, `docs/agents/bugs.md` of the branch `bug-sweep`.

## What was found

- **Algorithms are rarely there twice.** What looks alike mostly differs on purpose, in rounding, borders or order, as upstream does. Each page has a list of what must stay apart: read it before joining two things.
- **What repeats is around the algorithms:** declaring and reading options, a buffer with its size, a scene record with all fields written out, a file that must appear whole, a kernel's launch.
- **No clever types are needed.** Generics over a pixel or a number, traits with defaults, one `const` parameter and two small macros cover it. There is no place where higher-ranked bounds or a deeper hierarchy of traits would remove code. `cubecl` 0.11 hides the runtime itself, so our GPU code needs no generics over it.
- **The other gain is safety:** ten known bugs of Meshroom could not be written with the proposed types, and half-written files disappear.

## One name for each thing

Several parts propose the same. This is what holds:

| What | Where | Decision | Proposed in |
| --- | --- | --- | --- |
| `Image<T>` | `av-image` | `Raster<T>` of `av-panorama`, moved. Fields private, size checked when made | images 1, geometry 13 |
| Writing a file whole | `av-core` | A type `Unfinished`, and two functions on it: `replace_with(path, \|path\| ..)` and `replace(path, \|stream\| ..)`. Keeps the extension, never contains `matches.txt`, and has the loop for Windows of `meshroom-core` | images 3, geometry 10, meshroom |
| Making parts of a scene | `av-sfmdata` | `CameraPose::new(pose)`, `Landmark::new(..)`, `View::new(id, image)`, `SubPose::default()`. Readers of files go on writing every field | geometry 1, images 5 |
| A camera with its pose | `av-sfmdata` | `Camera<'a>` with `SfmData::camera_of` and `cameras` | geometry 5 |
| Undistorting an image | `av-image`, `av-camera` | `sample_by` and `Intrinsic::distorted_pixel` | images 4, programs 4 |
| A surface from a cloud | `av-fusecut` | `surface(cloud, cameras, settings, progress)` | programs 4, dense 4 |
| A view's depth map | `av-depthmap` | Moved out of the program | dense 3, programs 4 |
| Starting a program | `av-cli` | `run(program, args, work)` with the threads in it | programs 2, dense 6 |
| Cancelling | `av-system` | `Progress::cancel` and `check`, no further parameter | programs 5, geometry 16, images 13 |
| Errors | each crate | Name the file once: `trait At { fn at(self, path) }`. One error type for each crate, not one for all | images 12, programs 3, meshroom 12 |
| GPU computing | `av-gpu` | Our own crate: typed `Buffer<T>`, splitting of launches, `GpuError`. For CubeCL only; egui's drawing stays with Meshroom, and it must not depend on `burn` | dense 1, 10, 11 |

## Order

Each step stands alone and can be a commit. Steps in one row can be done in any order.

| Step | What | Why then |
| --- | --- | --- |
| 1 | `av_core::replace`; scene constructors; defaults in the robust kernels' traits; egui helpers; `Task<T>` | Small, no risk for results, and later steps touch the same lines |
| 2 | A test that writes every program's options, defaults and help to a file | Protects step 3 |
| 3 | `options!` and names as enums, program by program; `av_cli::run` | The largest saving: 2,300 lines |
| 4 | `Image<T>`, then one EXR writer, `sample_by` | Before image code moves out of programs |
| 5 | `av-gpu` with `GpuError` and launch structs | Before the next kernel outside depth maps |
| 6 | Pipelines out of the programs: meshing, depth maps, image processing, HDR, exports | What a C API needs most; moves 2,900 lines |
| 7 | Meshroom: links as values, `Change` in the engine, statuses, then the open project as one value, then splitting `app.rs`, `graph.rs`, `view3d.rs` | Fix the bugs named there with it |
| 8 | Everything else marked "do it" | When the files are open anyway |
| 9 | Cancelling, a profile for the library, engine without process-wide state | With the first step of the C API |

## For a C API

**Missing today**, most important first:

1. **Functions to call.** Depth maps, meshing, image processing, HDR and the exports are put together in the programs, out of reach (step 6).
2. **Owned handles.** `Tracks<'a>`, `KdForest<'a>`, `Frames<'a>`, `Editor<'a>` and others borrow. Inside Rust that is right; the API needs an owner beside them: tracks with their index, a search index with its descriptors, frames with their video.
3. **Errors, not panics.** Lost GPUs, images of a wrong size and some empty inputs panic. The release profile has `panic = "abort"`, so a library built with it ends the caller's program and `catch_unwind` has no effect; it needs a profile of its own that unwinds. The same holds for `catch_unwind` in `meshroom-plugin` today.
4. **Cancelling.** Nothing can be stopped but by ending the process.
5. **Nothing process-wide.** The watched GPU, `registry()`, environment variables that are set or read deep inside (`ColorConfig::from_environment` in 32 places), the global thread pool.

**Good already:** `SfmData`, `Mesh`, `Regions`, `Project` are owned and free of lifetimes; long functions take `&Progress`; crates do not print or exit; most have their own error enums.

## Decisions to make

- **The `options!` macro** is ours, 108 lines. The alternative without a macro, shared builders and accessors only, saves about 700 lines instead of 1,900 and leaves options named by text. `clap`'s derive needs a further dependency and as many lines as the macro.
- **Ranges of views** past the end are an error in some programs and nothing to do in others, and negative seeds other than -1 mean two things ([programs](programs.md), 8).
- **`--maxCoresAvailable`** has no effect in 27 programs that start no threads of their own; `av_cli::run` would make it work everywhere.
- **Dependencies:** none of the proposals needs a new one. `av-hdr` and `av-panorama` would depend on one more crate of ours each.

## Tested so far

- `options!` on `meshDecimate`, `depthMapFiltering` and `sfmTriangulation`: same help, same options.
- Signatures of the other larger proposals compiled as sketches with stand-ins. No proposal was built into the workspace, and no kernel was compiled for `av-gpu`.
- Counts behind the largest savings were checked a second time.
