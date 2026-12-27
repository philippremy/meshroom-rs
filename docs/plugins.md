# Plugins

A plugin adds node types to Meshroom and brings the programs that compute them. It is a folder; nothing of it is Python, and upstream's plugins, which are, do not load.

```
segmentation/
  plugin.json    what it is, and what it needs downloaded
  nodes/*.json   its node types
  bin/           the programs its nodes run
  licenses/      whatever its licences ask for
```

A plugin's programs run with the user's rights: only install those you trust.

## Where Meshroom looks

At start, in this order; the first plugin of a name counts:

1. The user's own folder: `~/Library/Application Support/AliceVision/Meshroom/Plugins`, `%LOCALAPPDATA%\AliceVision\Meshroom\Plugins` or `~/.local/share/AliceVision/Meshroom/Plugins`. The Downloads window opens it.
2. Each folder in `MESHROOM_PLUGINS_PATH`, a plugin itself or a folder of them.
3. `plugins` in Meshroom's package.

The Downloads window lists the plugins found, and why one could not be loaded. To remove one, delete its folder. There is no catalogue to install from.

## `plugin.json`

```json
{
 "name": "Segmentation",
 "version": "0.1.0",
 "description": "Masks of what a text names, with Meta's SAM 3.",
 "license": "MPL-2.0",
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

`downloads` is for what is too large to come with the plugin. When a node about to be computed has `${VARIABLE}` in its command and nothing sets that variable, Meshroom offers the download, shows its licence, if it has one, for the user to agree to, and checks each file against its SHA-256. The variable's value is then the folder, or the file if there is one file and no `folder`. Only HTTPS is allowed, and files go nowhere but to Meshroom's downloads. Change `folder` with the files' version, so that an old one is not taken for the new.

## Nodes

The files are those of AliceVision's own nodes (`crates/meshroom-core/nodes`, read by `src/desc.rs`), with `"kind": "commandLine"` and `"mrNodeType": "COMMANDLINE"`. The first word of `commandLine` is the program: the one in `bin`, else one on `PATH`. A plugin with a node type whose name is in use already is refused.

A program may be written in anything. It gets its arguments as AliceVision's programs do, runs in the node's cache folder, and what it prints is the log; an exit code other than 0 is a failure. One in Rust that uses `av-cli` also reports its progress.
