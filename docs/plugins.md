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

**Either kind** may be written in anything. It gets its arguments as AliceVision's programs do, runs in the node's cache folder, and what it prints is the log; an exit code other than 0 is a failure. One in Rust that uses `av-cli` also reports its progress.

The plugins that come with Meshroom are described in [agents/plugins.md](agents/plugins.md).
