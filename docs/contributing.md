# Contributing

## Building

Rust and the system's compiler tools (Xcode's on macOS, Visual Studio's on Windows) are all that is needed there; `rust-toolchain.toml` has the version. On Linux, [agents/meshroom.md](agents/meshroom.md#packages) says what the packages are built with.

```sh
cargo run --release                          # Meshroom
cargo build --release -p alicevision         # the programs, with a link for each in target/release
cargo bundler plugins                        # all plugins, for a Meshroom started by Cargo
cargo bundler macos                          # a package; also windows and linux
```

To compute, a Meshroom started by Cargo has to find the programs: put `target/release` on `PATH`, or set `MESHROOM_PLUGINS_PATH` to `tmp/bundle/plugins`.

## Where code goes

- **A program** is a module in `plugins/alicevision/src/programs` with a line in `programs.list`. It reads the options and files; the work is done in `crates/av-*`.
- **Library code** goes to the crate whose upstream module it is from: see the [table](architecture.md#crates). If two crates need it, it goes to the lowest one that fits, not a second time into the other.
- **A new dependency** is asked about first, each on its own.

## Tests

```sh
cargo test --workspace                       # with --release, much faster to run
cargo test --release -p alicevision --test panorama -- --ignored      # one of the slow ones
```

- **Unit tests** are in `tests/unit` of each crate, in a file of the same path as in `src`: `src/scans.rs` has its tests in `tests/unit/scans.rs`. The source file names them, so they can test what is private:

  ```rust
  #[cfg(test)]
  #[path = "../tests/unit/scans.rs"]
  mod tests;
  ```

  Those of `src/main.rs` are in `tests/unit/program.rs`, as Cargo would take `tests/unit/main.rs` for a test program.
- **Tests of a whole crate or program** are in `tests/`, as Cargo has it.
- **Slow tests**, and those that need a GPU or something else that may be missing, are ignored, with the reason.
- **No test passes because its data is missing.** It fails and says what to do, or is ignored.

### Test data

Small files stay in `tests/data` of their crate. Large ones are in the submodule `test-data`, which a clone does not contain until it is asked for:

```sh
git submodule update --init --checkout test-data
```

Tests find them with `av_testdata::path`. New files need a license that allows sharing them, and a line in the table of that repository's README with their source and license. GitHub takes files up to 100 MB.

## Before a change is done

- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets` say nothing.
- A change to the math is compared with upstream: `baseline/README.md` has the scripts.
- The docs say what is so now, not how it came to be. These pages are for people and short; [agents](agents/README.md) has the details. What changes something in one usually changes it in the other.
- A new gap, or a bug found in upstream, is listed in [agents/gaps.md](agents/gaps.md) or [agents/upstream-quirks.md](agents/upstream-quirks.md).

`tools/bundler` is a workspace of its own: format, check and test it in its folder.
