# Plugins

A plugin adds node types to Meshroom and brings the programs that compute them, in a library, as executables or both. AliceVision itself is one, with programs only: its nodes are built into Meshroom. Nothing of a plugin is Python, and upstream's plugins, which are, do not load.

It is a folder:

```
ImageSegmentation/
  plugin.json    what it is, and what it needs downloaded
  nodes/*.json   its node types, if it has any
  bin/           its library (ImageSegmentation.dll, libImageSegmentation.so or .dylib)
                 and executables
  licenses/      whatever its licences ask for; the bundler adds those of what is built in
```

or, on macOS, a loadable bundle:

```
ImageSegmentation.bundle/Contents/
  Info.plist
  MacOS/         the library, with the plugin's plain name, and executables
  Resources/     plugin.json and everything else
```

A plugin's programs run with the user's rights: only install those you trust.

## Where Meshroom looks

At start, in this order; the first plugin of a name counts:

1. The user's own folder: `~/Library/Application Support/AliceVision/Meshroom/Plugins`, `%LOCALAPPDATA%\AliceVision\Meshroom\Plugins` or `~/.local/share/AliceVision/Meshroom/Plugins`. The Downloads window opens it.
2. Each folder in `MESHROOM_PLUGINS_PATH`, a plugin itself or a folder of them.
3. Meshroom's package: `Contents/PlugIns` on macOS, else `plugins`.

The Downloads window lists the plugins found, and why one could not be loaded. To remove one, delete its folder. There is no catalogue to install from.

## `plugin.json`

```json
{
 "name": "ImageSegmentation",
 "version": "1.7.2",
 "description": "Masks of what a text names, with Meta's SAM 3.",
 "license": "MPL-2.0",
 "library": "ImageSegmentation",
 "downloads": [
  {
   "name": "SAM 3 Model",
   "purpose": "Image segmentation uses it to find what the prompt names.",
   "variable": "RDS_SAM3_MODEL_PATH",
   "folder": "sam3-6d06f0a5",
   "license": {"name": "SAM License", "file": "licenses/LICENSE-SAM3.txt"},
   "files": [
    {"file": "tokenizer.json", "url": "https://…", "sha256": "…", "size": 3642073}
   ]
  }
 ]
}
```

Only `name` and `version` are required. The version of a plugin ported from upstream is upstream's at the ported nodes: AliceVision's, 1.7.2 of [mrSegmentation](https://github.com/meshroomHub/mrSegmentation) and 1.1.1 of [mrBlenderSfmRenderer](https://github.com/meshroomHub/mrBlenderSfmRenderer). A test compares `plugin.json` with `Cargo.toml`.

- `library` names the plugin's library, without the prefix and extension that the system gives it.
- `programs` is what the names of programs begin with that the plugin has for any node, not only its own. AliceVision's is `aliceVision_`.
- `variables` are environment variables and the plugin's files they are set to when Meshroom starts, unless they are set already. AliceVision's name its camera database and colour configuration.

`downloads` is for what is too large to come with the plugin. When a node about to be computed has `${VARIABLE}` in its command and nothing sets that variable, Meshroom offers the download, shows its licence, if it has one, for the user to agree to, and checks each file against its SHA-256. The variable's value is then the folder, or the file if there is one file and no `folder`. Only HTTPS is allowed, and files go nowhere but to Meshroom's downloads. Change `folder` with the files' version, so that an old one is not taken for the new.

## Nodes

The files are those of AliceVision's own nodes (`crates/meshroom-core/nodes`, read by `src/desc.rs`), with `"kind": "commandLine"` and `"mrNodeType": "COMMANDLINE"`. The first word of `commandLine` is the program. A node needs a `size`, `{"static": 1}` if it is computed in one go. A plugin with a node type whose name is in use already is refused.

## Programs

Meshroom tries these in order, first in the node's own plugin, then in those whose `programs` fit the name:

1. the plugin's library, if it has one that can be loaded and has the program;
2. the plugin's executable of that name;
3. at last, the executable of that name on `PATH`. This is how a Meshroom run by Cargo finds the port's programs, and how upstream's can be used.

A program that ran and failed is not tried another way.

**A library** is loaded by `MeshroomWorker` (`crates/meshroom-worker`), a small executable that Meshroom starts for each program, so that one can be stopped, crash or run out of memory without Meshroom. It is next to Meshroom, or in `Contents/Helpers` on macOS; `MESHROOM_WORKER` chooses another. Without one, libraries are passed over. The library exports one C function:

```c
int32_t meshroom_plugin_run(uint32_t version, const char *program,
                            uint32_t count, const char *const *arguments);
```

It runs the named program and returns its exit code; 126 if it does not know `version`, which is 1, and 127 if it has no such program, so a program should not return these itself. `arguments` are those after the program's name, in UTF-8 on Windows. In Rust, `meshroom_plugin::export!` (`crates/meshroom-plugin`) makes the function. `MESHROOM_PLUGIN_LIBRARY` is the library's file.

- For plugins in `plugins/`, the bundler copies what is in their `data/` next to `plugin.json`, with the files that `bundle.json` lists (as `downloads` does), which it downloads.
- The bundler gives a library its name and, on macOS, the plugin's version: `@rpath/Mine.bundle/Contents/MacOS/Mine` with 3.4.0, compatible with 3, for a plugin of version `3.4.0-develop`, and `libMine.so` on Linux. Meshroom goes by neither: it loads libraries by their path.
- The library is built with the crate type `cdylib`. CubeCL needs one linker argument more on macOS, which `tools/bundler/src/plugins.rs` gives.
- What asks for the running executable gets the worker. On Windows CubeCL does so for the key of its cache of compiled programs: a plugin that turns that on needs a cache folder for each build, as the segmentation plugin has.

**Either kind** may be written in anything. It gets its arguments as AliceVision's programs do, runs in the node's cache folder, and what it prints is the log; an exit code other than 0 is a failure. One in Rust that uses `av-cli` also reports its progress.

## Segmentation

`plugins/segmentation` is a plugin that comes with Meshroom: `ImageSegmentationSam3` and `VideoSegmentationSam3`, nodes of [mrSegmentation](https://github.com/meshroomHub/mrSegmentation), rewritten on [`burn`](https://github.com/tracel-ai/burn) with SAM 3. Only it and depth estimation link `burn` and its some hundred crates, though all share one workspace and lock file. One of them wants `rc.exe` for Windows' MSVC target: to only run Clippy for that elsewhere, an `rc.exe` on the `PATH` that writes an empty file does. `cargo bundler plugins` builds all plugins into `tmp/bundle/plugins`, and the worker, for a Meshroom run by Cargo in release mode with `MESHROOM_PLUGINS_PATH` set to that.

- **The model** is Meta's own `model.safetensors` (3.4 GB) with its tokenizer, under Meta's SAM License, which excludes some uses (military and weapons among them). [Meta's page](https://huggingface.co/facebook/sam3) gives it only after a request that is approved by hand, so it comes from the [copy on ModelScope](https://modelscope.cn/models/facebook/sam3) that upstream's plugin uses too. `plugin.json` has the SHA-256 that Meta's page lists for it, so no other file is accepted. One got from Meta works as well: set `RDS_SAM3_MODEL_PATH` to a folder with both files.
- **Nothing is converted beforehand**: the program reads the weights from that file and rounds them to half precision while it loads them. `src/sam3/*.weights` says where each one is.
- **The code** of its three networks (`src/sam3/*.rs`) was generated by `burn-onnx` from a third party's [ONNX export](https://huggingface.co/tepirale/sam3-ONNX), which only a developer needs; `plugins/segmentation/import` says how. All of the export's weights were found in Meta's file with equal values in half precision.
- **Checked** against ONNX Runtime running that export in full precision, on three photos: the same instances are found, with scores within 0.002, and the masks overlap by 99.9 % or more. The prompt's tokens equal those of Hugging Face's Python library.
- **Cost** on an Apple M4 Pro: about 2 s per image of 6 to 8 megapixels plus reading it, some 6 s more to load the model, and 7 GB of memory at the peak. The first run ever takes 45 s longer, in which `burn` finds out which of its GPU programs are fastest; that is kept in the system's cache folder (`MESHROOM_SEGMENTATION_CACHE` chooses another).
- **Prompts** are English: `hand` finds hands, the French `main` finds nothing.

`VideoSegmentationSam3` finds the same in each image, and follows it into the next ones with SAM 3's tracker, so it is also masked where it cannot be recognized in a single image.

- **The tracker's network** (`src/sam3/tracker.rs`) is written by hand after Hugging Face's `transformers`, as the ONNX export does not have it. Its weights are in the same file. It shares the image encoder, which gives its features before they are made ready for the detector as a fourth output (`import/finish.py` adds that to the generated code).
- **The rules** (`src/video.rs`) say what is new, what is the same as before, and what was a mistake: something new that is not found again in 8 of its first 15 images is removed from all of them. They are on the CPU, and tested without the network.
- **Meta's code decides** where Hugging Face's differs from it, as upstream's node runs Meta's: how a new thing's mask is made larger, which token describes it, how masks are corrected every 16 images, and that images in which a thing was hardly seen are not remembered.
- **Checked** against `transformers` in PyTorch on a film of a shelf. Step by step with the same input, masks overlap by 99.9 %. Over whole films, with the first two differences above changed there as Meta has them, the same things are found with the same numbers. The masks of a statue overlap by 99.5 % in most of 8 images (97.8 % in the worst), and those of five small cards, some 80 pixels large in 1920, by 97.3 to 99.1 % in 24. Meta's own code needs CUDA, so was only read. `import/README.md` says how to compare the steps.
- **Cost** on an Apple M4 Pro: 2 s per image, and 0.5 s more for each thing that is followed. Twice that with `combineFwdAndBwdSeg`. 4 GB of memory at the peak.

## Depth estimation

`plugins/depth` is a plugin that comes with Meshroom: `DepthAnything3` estimates the depth of each image on its own with [Depth Anything 3](https://github.com/ByteDance-Seed/Depth-Anything-3), on `burn`. It is not a port of upstream's [mrDepthEstimation](https://github.com/meshroomHub/mrDepthEstimation), whose node `DepthEstimation` has other settings and writes inverse depths, so it has a name of its own.

- **The model** is its makers' `model.safetensors` (1.3 GB) of [DA3METRIC-LARGE](https://huggingface.co/depth-anything/DA3METRIC-LARGE), under the Apache License 2.0. Upstream's default, MoGe, was passed over as its weights are for non-commercial use only. The program reads the file as it is, in full precision: half precision changes depths by up to 3 % and saves a quarter of the time.
- **The depth maps** are `depth_<image>.exr`, as AliceVision's `depthmapTracksInjecting` looks for them: the distance along the camera's axis in meters, infinite where there is sky. They are as large as what the network looks at, 504 pixels on the longer side unless the node says otherwise, and turned as the image is stored.
- **Meters** need the focal length, which is the scene's (`CameraInit` estimates one if the photo names none). Without a camera there is a warning, and the depths only have the right proportions.
- **Checked** against PyTorch running the network's own code, with the same input: off by less than 0.0001 % on average (`examples/compare.rs` and `reference.py`).
- **Cost** on an Apple M4 Pro: 0.4 s per image plus reading it. The first image of each size ever takes up to 45 s longer, as with segmentation (`MESHROOM_DEPTH_CACHE` chooses the cache folder).
- **They are estimates**: on 21 photos of a glossy white table, its top was even to 5 mm in each depth map, but 38 mm off the measured one in the median, by another amount in each photo. Fitted to measured points they are much closer.

`plugins/neural` is no plugin, but what segmentation and depth estimation share: opening the GPU, the cache of its programs, and turning images the right way up.

## Depth map filling

`plugins/depth-fill` is a plugin that comes with Meshroom: `DepthMapFill` goes between `DepthMapFilter` and `Meshing` and fills what is missing in measured depth maps with those of `DepthAnything3`, for surfaces with too little texture to be measured. It is a plugin of its own so that AliceVision's nodes stay as upstream has them, and needs neither a network nor a GPU.

- **The fit** (`fill.rs`): each image's estimated depths get a coarse grid of factors. All grids are solved for together, so that the depths match the measured ones and images agree on what they both see. Near measured depths, of any image, they are then moved onto those.
- **Filled** is only what no other two images measured, what at least two others (`minViews`) have at the same place to 1 % (`tolerance`), and what is not at an edge or masked in the images (`imagesFolder`). Measured depths never change.
- **Inputs**: besides the depth maps and their scene, the estimated depth maps and the scene they were made from, whose cameras still have their distortion.
- **The template** `photogrammetryPlainSurfaces` has it, with the settings of other nodes that matter as much for large plain surfaces: `Meshing` leaves out what is far from the reconstruction's points unless `estimateSpaceFromSfM` is off, and `MeshFiltering` removes the large triangles of even surfaces unless `filterLargeTrianglesFactor` is 0.
- **Measured** on two sets of photos, with those settings: of a plain white wall (15 photos), 93 % was in the mesh to 3 cm and 81 % to 1 cm, against 55 % without filling; of a glossy white table (21 photos), 99 % to 1 cm against 97 %, and 93 % to 5 mm with and without. Filling took 5 s.
- **Limits**: filled surfaces are estimates, not for measuring. Where nothing was measured nearby, thin steps of some millimeters stay between the parts of different photos.

## Scene preview

`plugins/scene-preview` is a plugin that comes with Meshroom: `ScenePreview`, the last node of the camera tracking templates, draws a reconstruction over its photos to show whether the cameras are right. It is our own program with the inputs of upstream's node, whose repository names no licence.

- **A mesh** is drawn as lines by [Blender](https://www.blender.org), which has to be installed: found by the node's Blender Command, on `PATH`, or where its installers put it. The program hands Blender the mesh and the cameras and a script (`src/render.py`), gets white lines on black, and puts them over the photos itself. So every photo and mesh format of the port works, masks apply, and the lens's distortion is allowed for.
- **The landmarks** are drawn when there is no mesh, or when the model is a scene file: then they are that file's. This does not need Blender.
- **Blender ends with the program**, also when that is stopped: the script waits for the end of its standard input.
- **Cost** on an Apple M4 Pro: 3 to 4 s per photo of 12 megapixels, by the CPU, as only that works without a screen.
