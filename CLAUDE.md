# CLAUDE.md

A Rust rewrite of [AliceVision](https://github.com/alicevision/AliceVision). A very large, long-running project: port part by part and decide things as they come up.

## Rules

- **Executables first.** The goal is to port and make work the programs under upstream's `src/software` (116 in scope). No public library API is targeted, and there is no API or ABI stability guarantee. A C or C++ API is deferred.
- **Adapt, don't transliterate.** C++ concepts and implementation details that don't fit Rust are redesigned.
- **Meshroom drop-in replacement**, ideally: same program names, flags and file formats.
- **Math must give the same results** as upstream where we implement it. Other behaviour may differ: logging only has to be as good as Boost.Log or better, not byte-identical.
- **As few C/C++ dependencies as possible**, even if a Rust replacement gives different (possibly better) results.
- **Dependencies:** prefer a crate that does the job correctly over writing our own. Ask the user about each dependency individually before choosing.
- **Upstream bugs** get fixed in the port, not reproduced.
- **Known gaps** are listed in `docs/agents/gaps.md`, briefly, with why and where. Update it in the same change that opens or closes one.
- **Upstream bugs and quirks** that can give surprising results are listed in `docs/agents/upstream-quirks.md`, whether fixed or kept. Update it in the same change.
- **One binary** for all programs, run through `aliceVision_<name>` links. In Meshroom's packages the same programs are a library instead, in AliceVision's plugin, run by `MeshroomWorker` (`docs/plugins.md`).
- **Both sets of docs change together.** `docs/*.md` are short pages for people, `docs/agents/` has the details by topic ([index](docs/agents/README.md)). Update both in the same change. They say what is so now, not how it came to be; neither do comments.
- **Temporary files** go in `./tmp`, including any scratch space agents use. Never the system temp directory or a session scratchpad: the project needs a lot of space and must stay on the external drive.
- **Don't rebuild the baseline's dependencies** without asking: it takes very long. Upstream is a reference, not something to fix or polish.

## Where new code goes

- **A program:** a module in `plugins/alicevision/src/programs` and a line in `programs.list`. It reads options and files; the work is done in `crates/av-*`.
- **Library code:** the crate whose upstream module it is from, by the table in `docs/architecture.md`. What two crates need goes to the lowest one that fits, never a second time into the other. If upstream computes the same thing in two ways, both stand side by side in one crate (as in `av-numeric`), with a line on the difference.
- **A new crate** gets a row in that table. No crate in `crates/` may depend on `api/`, which is reserved for a C and C++ API.
- **Unit tests:** `tests/unit/<path as in src>.rs` of the crate, named in the source file by `#[cfg(test)] #[path = "../tests/unit/<path>.rs"] mod tests;`. Those of `src/main.rs` are in `tests/unit/program.rs`. No test code in `src`, but for small helpers that need private items.
- **Tests of a whole crate or program:** `tests/*.rs`. Slow ones, and those that need a GPU or upstream's build, are `#[ignore = "why"]`.
- **Test data:** small files in the crate's `tests/data`, large ones in the submodule `test-data`, found with `av_testdata::path`, with source and license in its README. A test never passes because its data is missing: it fails and says what to do.

## Deferred

- The DepthMap library and its software (CUDA only; upstream's AdaptiveCpp port for macOS has not landed).
- CUDA dependencies such as PopSift.
- A cross-platform GPGPU solution: to be discussed later.

## Layout

- `crates/`: what gets linked in: `meshroom*` (the interface, its command line, its engine, the worker that runs plugins' libraries and what they export) and one `av-*` library per group of upstream modules. `docs/architecture.md` has what each is for.
- `plugins/`: what Meshroom loads, in the same workspace (`docs/plugins.md`). `plugins/alicevision` has the ported programs (the binary and its library).
- `licenses/`: the original notices of AliceVision, Meshroom and other projects the port is derived from; the bundler puts them into every package. Add those of any other project whose code is ported.
- `tools/bundler`: builds Meshroom's packages (`cargo bundler --help`), a workspace of its own.
- `test-data/`: a submodule with the large files of tests, not fetched by itself.
- `baseline/`: scripts that build upstream AliceVision to compare the port against. See `baseline/README.md`.
- `tmp/`: everything generated but Cargo's output, which is in `target` (both ignored by git). Upstream sources are in `tmp/upstream/AliceVision`, the Monstree test images ([dataset_monstree](https://github.com/alicevision/dataset_monstree)) in `tmp/datasets/monstree`.

`/Volumes/AliceVision/AliceVision-NewBuild` is a separate project. Don't read it or take rules from it.
