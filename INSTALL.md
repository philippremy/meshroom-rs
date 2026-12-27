# Installation of Meshroom

Because Meshroom runs the different AliceVision CLIs in a pipeline (and Cargo has no concept of creating symlinks to a single executable), you should use the small bundler tool. It also ensures that all resources are bundled with the application.

## Build for macOS (results in Meshroom.app)

`cargo bundler macos`

## Build for Windows (can be cross-compiled, results in a installer)

`cargo bundler windows`

By default, Cargo will cross-compile using the `x86_64-pc-windows-gnullvm` target.
