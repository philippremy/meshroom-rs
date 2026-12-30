# Known bugs

A sweep through all of the code found 78 bugs that are not fixed yet: 7 serious, 27 medium and 44 small ones, and 11 wrong statements in docs and comments. The [complete list](agents/bugs.md) says for each where it is, why it happens, how to fix it and how to test that. The most important:

## Work can be lost

- **Points picked by hand:** saving a project empties the survey points of `MeshResection` and the shapes of `SphereDetection`, even if nothing was changed. Copying nodes does too. Keep a copy of such projects.
- **Unsaved changes:** Cmd+Q on macOS closes without asking, as does closing the window a second time while it asks. Text typed in the node editor is probably lost if something else is clicked before Enter.
- **The project file** is written over in place, so a full disk or a crash while saving can destroy it. Saving also replaces what another program changed meanwhile.
- **Projects from before file version 2.2** open without a warning, and saving can change them for good.
- **Photos:** `imageProcessing` with `--keepImageFilename` can replace the originals if the output folder is given as a relative path. This does not concern Meshroom.

## Nodes that fail or do nothing

- **Boxes and shifts to the left of the origin:** `Meshing`, `LidarMeshing` and `SfMTransform` do not start if the first number is negative.
- **An empty images folder,** the default, ends `DepthMap` and `Texturing` unless a folder is linked.
- **"Compute" for the whole graph** stops after downloading what was missing. Press it again.
- **Failed nodes** can count as computed the next time.
- **Masks** are not used in the two templates for nodal camera tracking, and `--maskHelperPointsWeight` of `Meshing` has no effect.

## Results that are wrong

- **Alembic:** cameras in a group that is moved itself get wrong poses.
- **After changing a parameter** of a computed project, nodes still show their old results as current. F5 helps.
- **Fisheye and 360 degree cameras:** points placed on a mesh or a scan are in the wrong place.
- **Lens calibrations** are too strong on images that are a crop of the calibrated ones.
- **Survey points** stay where they were when a scene is moved or merged.
- **Large sets of images** give `Meshing` about four times the points they should.
