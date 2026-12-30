<div align="center">
  <img src="crates/meshroom/bundle/Meshroom.svg" width="200" />
  <h1>Meshroom, rewritten in Rust</h1>
</div>

<p align="center">
    <a href="https://app.fossa.com/projects/custom%2B48440%2Fgithub.com%2Fphilippremy%2Fmeshroom-rs?ref=badge_shield&issueType=license" alt="FOSSA Status"><img src="https://app.fossa.com/api/projects/custom%2B48440%2Fgithub.com%2Fphilippremy%2Fmeshroom-rs.svg?type=shield&issueType=license"/></a>
    <a href="https://app.fossa.com/projects/custom%2B48440%2Fgithub.com%2Fphilippremy%2Fmeshroom-rs?ref=badge_shield&issueType=security" alt="FOSSA Status"><img src="https://app.fossa.com/api/projects/custom%2B48440%2Fgithub.com%2Fphilippremy%2Fmeshroom-rs.svg?type=shield&issueType=security"/></a>
</p>

*Disclosure: This project uses AI extensively. I understand if you don't feel comfortable using this code, whatever your reasons might be.*

This repository is a WIP project to rewrite Meshroom (and AliceVision) in Rust. It aims to be compatible with upstream AliceVision and Meshroom while improving the integration between the two at the same time.

## Reasoning

The main reason for the rewrite is the current state of the upstream build. It depends on many and very complicated dependencies, through its build system *CMake*. Building it correctly is unusually hard. I attempted to rewrite the build system (by hand and with the help of AI), but many of the dependencies do funny things with their build system. Agents have gotten a lot better at writing reasonable Rust code, therefore I just started to port AliceVision piece-by-piece. Meshroom then followed. We will see where this leads us.

## Status

The project can currently run a full photogrammetry pipeline in pure Rust, with some settings (especially regarding feature extraction types) not being implemented yet.

[What is missing](docs/gaps.md) has the most important gaps, and links to all of them.

On Windows and Linux, x86-64 processors need AVX2: Intel Core from 2013 on, AMD Ryzen, or newer.

## Similarity with upstream

The project aims to be compatible with upstream Meshroom and AliceVision where it is feasable and makes sense. Upstream has some bugs and quirks which are fixed in the port. While upstream AliceVision is machine-, OS- and compiler-dependant, the port aims to be deterministic.

[Differences from upstream](docs/differences.md) says where and why results differ.

## Camera RAW and licences

The project is under the MPL-2.0, as are AliceVision and Meshroom, which it is derived from. Their original notices, and those of other projects whose code it follows, are in [licenses](licenses). Packages contain them in `licenses`, with a `COPYING.md` that lists all libraries they are built with, and these libraries' licences.

Camera RAW files are read with [rawler](https://github.com/dnglab/dnglab), which is under the LGPL-2.1. It is behind the Cargo feature `lgpl`, which is on by default. To build without any LGPL code, and without support for RAW files:

```sh
cargo build --release -p alicevision --no-default-features
cargo build --release -p meshroom --no-default-features
```

## Performance

The project is targeted to be at least as fast and memory-efficient as upstream. In many cases, especially due to fearless concurrency and Rust's memory safety, the port will perform better than upstream.

## ABI, API and CLI compatibility

There are currently *no* stability guarantees for API and ABI. Due to upstream being written in C++ and heavily depending on third-party project types, API compatibility with upstream is very unlikely. The project should currently not be used as a library.

The CLIs are targeted to be backwards-compatible with upstream, only fixing bugs along the way.

## I want feature XY to be ported next

Then either do it yourself or be patient. The whole thing is largely an experiment and I will likely not have the resources to actively maintain it. I will add features and fill in gaps as I see fit.

## I want to contribute!

You can tinker with the project as much as you like, but it currently is not really in a state where I will actively review pull requests or foreign code. You can still open them, but I won't promise when (if ever) I will get around to look at it. [Contributing](docs/contributing.md) says how to build and test it, and [architecture](docs/architecture.md) where things are.
