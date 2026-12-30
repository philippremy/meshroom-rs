# Programs

Upstream installs each program as `aliceVision_<name>` with a version suffix. The port is one binary, `alicevision`, which runs the program named by the link it was started through. `plugins/alicevision/programs.list` is the list of ported programs, with the version upstream's source gives each command line (a test compares them): `build.rs` makes the program table from it and a link `aliceVision_<name>` next to the executable (`target/<profile>/`, on every `cargo build`, `check` or `run`; links of programs removed from the list are deleted). `--version` and the log's first line give both that version and the project's, `workspace.package.version` in `Cargo.toml`, which all `av-*` crates have; AliceVision's `plugin.json` repeats it. To port a program, add a line there and the module to `src/programs/mod.rs`. Only unix makes links so far; `cargo install` installs the executable only.

In Meshroom's packages the same programs are a library in AliceVision's [plugin](../plugins.md), which `plugins/alicevision/src/lib.rs` exports and a separate process, `MeshroomWorker`, loads. There are no links then. `cargo bundler alicevision` makes the executable with all its links and data, laid out as upstream installs AliceVision, to put in the place of one.

## What Meshroom passes

- **Arguments.** Meshroom passes `--name value`. Strings are quoted, booleans are `True` or `False`, and lists are either several space-separated values or one joined string. Upstream parses with Boost.ProgramOptions defaults, which also accept `1`/`0` and abbreviated option names, and it has no `--help`.
- **`clap`** covers these: `infer_long_args`, `allow_negative_numbers` and a custom boolean parser make up the forms above. It doesn't recognise negative numbers with an exponent (`-1e-05`, as Python prints small values), so `av-cli` rewrites those without one before parsing. `allow_hyphen_values` is no substitute: list options then swallow the options after them.
- **Pipeline.** `photogrammetry.mgt` runs TracksBuilding, RelativePoseEstimating, SfMBootStrapping and SfMExpanding rather than `incrementalSfM`, and passes its own node defaults. `baseline/reference_chain.sh` runs that chain, as far as it is ported, on the outputs of `baseline/reference.sh`.
- **Python.** Node files that import `pyalicevision` are not used: Meshroom has its own node descriptions ([meshroom.md](meshroom.md)).

## x86-64-v3

On Windows and Linux, x86-64 programs are compiled for x86-64-v3 (AVX2, FMA; Intel Core from 2013 on, AMD Ryzen): `.cargo/config.toml`, for all builds, so that tests run what is shipped. Not on macOS, as Rosetta hides AVX2 unless asked. In a virtual machine or emulator that hides it, x86-64 builds do not run either (CrossOver: `ROSETTA_ADVERTISE_AVX=1`).

Measured on a Core i5-11320H under Windows, without link-time optimization, against builds for any x86-64: extracting features 1.98 times as fast, image filters 1.30, texturing 1.27, undistorting 1.09, and the depth filter 0.93 (not looked into); matching, camera positions, meshing and mesh filtering the same. All ten stages together took 246 s instead of 288 s, with the same results (meshing's not compared: random seed).

An older processor would end the programs without a word, so `av_system::check_processor!()` in each `main.rs` has the processor checked before anything else runs, and a message shown (`av-system/src/processor.rs`): on Windows in a box for Meshroom's window. On Linux it goes to the error output only, which a desktop does not show.
