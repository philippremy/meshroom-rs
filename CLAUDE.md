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
- **Known gaps** are listed in `docs/gaps.md`, briefly, with why and where. Update it in the same change that opens or closes one.
- **Upstream bugs and quirks** that can give surprising results are listed in `docs/agents/upstream-quirks.md`, whether fixed or kept. Update it in the same change.
- **One binary** for all programs, run through `aliceVision_<name>` links. In Meshroom's packages the same programs are a library instead, in AliceVision's plugin, run by `MeshroomWorker` (`docs/plugins.md`).
- **Temporary files** go in `./tmp`, including any scratch space agents use. Never the system temp directory or a session scratchpad: the project needs a lot of space and must stay on the external drive.
- **Don't rebuild the baseline's dependencies** without asking: it takes very long. Upstream is a reference, not something to fix or polish.

## Deferred

- The DepthMap library and its software (CUDA only; upstream's AdaptiveCpp port for macOS has not landed).
- CUDA dependencies such as PopSift.
- A cross-platform GPGPU solution: to be discussed later.

## Layout

- `crates/`: what gets linked in: `meshroom*` (the interface, its command line, its engine, the worker that runs plugins' libraries and what they export) and one `av-*` library per group of upstream modules. `docs/design.md` has the planned dependencies between them; add each one when code needs it.
- `plugins/`: what Meshroom loads, in the same workspace (`docs/plugins.md`). `plugins/alicevision` has the ported programs (the binary and its library).
- `licenses/`: the original notices of AliceVision, Meshroom and other projects the port is derived from; the bundler puts them into every package. Add those of any other project whose code is ported.
- `tools/bundler`: builds Meshroom's packages (`cargo bundler --help`), a workspace of its own.
- `baseline/`: scripts that build upstream AliceVision to compare the port against. See `baseline/README.md`.
- `tmp/`: everything generated but Cargo's output, which is in `target` (both ignored by git). Upstream sources are in `tmp/upstream/AliceVision`, the Monstree test images ([dataset_monstree](https://github.com/alicevision/dataset_monstree)) in `tmp/datasets/monstree`.

`/Volumes/AliceVision/AliceVision-NewBuild` is a separate project. Don't read it or take rules from it.
