# Known bugs

Defects found in the code by reading all of it, and not fixed yet: 7 high, 27 medium and 44 low, and 11 wrong statements in docs and comments. The change that fixes one takes it out here and in [../bugs.md](../bugs.md). What is missing is in [gaps.md](gaps.md), what upstream does wrong in [upstream-quirks.md](upstream-quirks.md); a bug that upstream has too gets its line there when it is fixed.

- **Severity:** high is wrong results, lost work or a failure in ordinary use; medium the same in plausible use; low is rare or cosmetic.
- **Evidence:** *reproduced* was shown with the built programs, *read* follows from the code, *likely* depends on something that was not tried.
- Paths are in `crates/`, those of the interface in `crates/meshroom/src`, bare names of programs in `plugins/alicevision/src/programs`.

## Overview

| | Bug | Severity | Evidence |
| --- | --- | --- | --- |
| P1 | Saving a project empties every value kept per view | high | reproduced |
| P2 | Projects of old file versions open as if they were current | high | reproduced |
| I1 | A changed node keeps the status of its old results | high | read |
| I2 | Cmd+Q on macOS closes without asking | high | read |
| I3 | Text typed in the node editor is lost when something else is clicked | high | likely |
| O1 | Lists of numbers are refused if the first is negative | high | reproduced |
| S1 | Nested transforms in an Alembic file are multiplied in the wrong order | high | read |
| P3 | A project is written over in place | medium | read |
| P4 | A node that failed before its chunks started counts as computed, or stays submitted | medium | reproduced |
| P5 | `meshroom_compute --node` succeeds without computing a node marked as running | medium | reproduced |
| P6 | A node with one chunk running and another failed is taken as done | medium | reproduced |
| P7 | Saving drops inputs and descriptions the port does not know | medium | reproduced |
| I4 | Closing the window a second time discards the changes | medium | read |
| I5 | "Compute" downloads what is missing, but does not compute | medium | read |
| I6 | A computation that waits for a download starts in another project | medium | read |
| I7 | Saving overwrites what another program changed | medium | read |
| I8 | Changes to a `CameraInit` during an import are undone | medium | read |
| O2 | An empty `--imagesFolder` is an error | medium | reproduced |
| O3 | `imageProcessing` can overwrite the source images | medium | reproduced |
| O4 | `exportImages` and `exportAnimatedCamera` let images of one name overwrite each other | medium | reproduced |
| S2 | Old `.abc` files with observations end the program | medium | read |
| S3 | A rig position without a pose gets one at the origin | medium | read |
| S4 | Several cameras in an Alembic file are mixed | medium | read |
| S5 | Damaged Alembic files end the program | medium | read |
| R1 | LO-RANSAC can stop after one try | medium | read |
| R2 | Points on a mesh are wrong for fisheye and 360 degree cameras | medium | read |
| R3 | Survey points and measured depths stay behind when a scene is moved | medium | read |
| C1 | A lens calibration is too strong on cropped images | medium | read |
| D1 | Meshing takes too many points | medium | read |
| D2 | `meshing --maskHelperPointsWeight` does nothing | medium | read |
| D3 | Texturing ends if no triangle lies whole in an image | medium | read |
| D4 | `depthMapFiltering` and `depthMapFill` refuse maps whose size does not divide | medium | read |
| T1 | The nodal tracking templates do not use their masks | medium | read |
| T2 | The scene preview draws points that the camera does not see | medium | read |

The low ones are only in the lists below.

## Projects and computing (`meshroom-core`, `meshroom-cli`)

### P1. Saving a project empties every value kept per view

High, reproduced. `meshroom-core/src/edit.rs:153` (`complete`)

The survey points of `MeshResection` and the shapes of `SphereDetection` become `{}` when a project is saved, also by `meshroom_batch -s`, and when nodes are copied or duplicated. A keyable attribute is completed with `value_or_default(desc, None)`, which drops the value given. The `uid` written is still that of the full values.

- **Fix:** Keep the object given, each value through `coerce`; the default only if it is no object.
- **Test:** `saved_text` of `tests/data/shapes/shapes.mg` keeps `observations`; the same after `duplicate` and copy and paste.
- **Upstream:** writes all pairs (`core/keyValues.py`, `getSerializedValues`).

### P2. Projects of old file versions open as if they were current

High, reproduced. `meshroom-core/src/evaluate.rs:172`, `project.rs` (`from_value`)

`nodesVersions` in the header (before 2.2), `{cache}` and `{uid0}` in outputs (before 2.0) and `attributes` are not read. Nodes of another major version open without the error, outputs are empty, and saving writes the file as 2.2, after which upstream does not convert it any more. Shown with files written by hand, not with a real old project.

- **Fix:** Convert as upstream does, or refuse files below 2.0 until then.
- **Test:** A file of format 1.1: the version error or filled outputs, and the same values after saving.
- **Upstream:** converts (`core/graph.py`, `_normalizeGraphContent`; `core/nodeFactory.py`, `_normalizeNodeData`).

### P3. A project is written over in place

Medium, read. `meshroom/src/app.rs:615`, `meshroom-cli/src/batch.rs:233`, `meshroom-core/src/project.rs:63`

A full disk, a lost network drive or a crash while saving leaves an empty or cut off file, and the old one is gone. Computing saves too.

- **Fix:** One function in `meshroom-core` that writes beside the file, syncs and renames.
- **Test:** Save to a small full disk image: the old file is still there.
- **Upstream:** writes `<name>.<hash>.tmp`, then `os.replace` (`core/graph.py`).

### P4. A node that failed before its chunks started counts as computed, or stays submitted

Medium, reproduced. `meshroom-core/src/compute.rs:787` (`fail_node`), `status.rs:55` (`node_status`)

`fail_node` writes no number of chunks, so `node_status` takes chunk 0 for the only one. If that is done, the next run says "computed already" with exit code 0, and nodes after it start with a part of the results. With `--forceCompute` it says "Already submitted or running" instead.

- **Fix:** Keep the chunk setup and set the chunks to `ERROR`; do not guess one chunk if `nodeStatus` has a status.
- **Test:** A node of 3 chunks, one done, whose input is missing: `meshroom_compute` fails twice.
- **Upstream:** sets every chunk to `ERROR`.

### P5. `meshroom_compute --node` succeeds without computing a node marked as running

Medium, reproduced. `meshroom-cli/src/compute.rs:177`, `meshroom-core/src/compute.rs:676`

After a kill or a restart a chunk stays `RUNNING`. The program then prints "Done" and exits with 0, so a render farm goes on without the results.

- **Fix:** Compute with a warning as upstream, or fail and name `--forceStatus`.
- **Test:** `0.status` with `RUNNING`: the exit code is not 0, or the node is computed.
- **Upstream:** computes.

### P6. A node with one chunk running and another failed is taken as done

Medium, reproduced. `meshroom-core/src/compute.rs:415` (`plan`), `:676` (`Worker::run`)

`plan` looks at the status of the whole node, where a failure hides the running chunk. Submitting the failed one then makes the whole "running", which the worker skips and counts as done.

- **Fix:** Look at the chunks in `plan`; the worker fails on a node whose chunks are not all done.
- **Test:** Status files `RUNNING`, `STOPPED`, `SUCCESS`: no "Done" with exit code 0.
- **Upstream:** looks at every chunk (`getAlreadySubmittedChunks`).

### P7. Saving drops inputs and descriptions the port does not know

Medium, reproduced. `meshroom-core/src/edit.rs:774` (`node_dict`), `:872` (`to_file`)

An input that this version of a node does not have, and the `nodeDescriptions` of unknown node types, are left out without a word. [gaps.md](gaps.md) says that the data of such nodes is kept.

- **Fix:** Keep unknown keys and stored descriptions, and warn when opening.
- **Test:** Save a project with an unknown input and an unknown type: both are in the file.
- **Upstream:** keeps them in a compatibility node.

### P8. Links to a folder above make images be found many times

Low, reproduced. `meshroom-core/src/import.rs:84`, `av-ingest/src/views.rs:39` (`list_images`)

A link in the image folder that leads back gives every image about 32 times, as views of their own; two such links multiply and do not end. Shown for `meshroom_batch -I`; `cameraInit` has the same by reading.

- **Fix:** Remember the folders on the way (canonical paths), or do not follow links to folders.
- **Test:** `ln -s . loop` in a folder with one image: one view.
- **Upstream:** `os.walk` does not follow links.

### P9. `--extern` replaces what the farm wrote of a node that is not split

Low, reproduced. `meshroom-core/src/compute.rs:735`

`nodeStatus` loses `EXTERN` and its `jobInfo`: the chunk setup of such a node never equals the stored one, which is `None`.

- **Fix:** Write only if there is no `nodeStatus`.
- **Test:** `nodeStatus` with a `jobInfo` stays as it is.

### P10. A render farm's job is never shown

Low, read. `meshroom-core/src/status.rs:71`

`jobName` is read, which no file has.

- **Fix:** Make it from `jobInfo`.
- **Test:** `node_status` with `jobInfo: {"jid": "77", "submitterName": "Tractor"}`.
- **Upstream:** `submitterName<jid>`.

### P11. A node linked to one of an unknown type cannot be deleted

Low, likely. `meshroom-core/src/edit.rs:568` (`remove_node`)

`disconnect` needs the description of the other node, so the error "no node type" ends it.

- **Fix:** Unlink in the JSON for unknown types.
- **Test:** `remove_node` on a project with an unknown type.

### P12. A very large sampling interval ends the program

Low, reproduced. `av-telemetry/src/protocol.rs:85`

`ALICEVISION_STATISTICS_INTERVAL=1e20` panics in `Duration::from_secs_f64`.

- **Fix:** Limit it, to a day for example.
- **Test:** `Interval::parse("1e20")` does not panic.

### P13. Two downloads of one file at once can leave a damaged one

Low, likely. `meshroom-core/src/downloads.rs:285` (`fetch_to`)

Both write the same `.part` file. The hash is of the bytes received, not of the file, and later only the size is checked.

- **Fix:** A name of its own for each `.part`, or a lock.
- **Test:** Two `fetch` calls with a slow local server, the second stopped.

## Meshroom's interface (`meshroom`)

### I1. A changed node keeps the status of its old results

High, read. `model.rs:509` (`Document::new`)

In a computed project that was opened, a node stays green after a parameter is changed, as do those after it, with the old log and folder, until F5 or the end of a computation. The `uid` stored in the file is preferred to the one worked out, and edits do not remove it. "Delete Data" is offered for the old folder, but looks in the new one.

- **Fix:** Take the worked out `uid`; the stored one only if the node cannot be evaluated.
- **Test:** `Document::open` on a computed project, then `with` a changed one: the status is `None`.
- **Upstream:** the folder follows the current values.

### I2. Cmd+Q on macOS closes without asking

High, read. `app.rs:1767`, `main.rs`

Unsaved changes are lost and a computation ends. The menu that winit makes sends `terminate:`, and nothing answers `applicationShouldTerminate:`, so there is no request to close.

- **Fix:** Give Quit an action that closes the window, or add `applicationShouldTerminate:`; `titlebar.rs` already works at that level.
- **Test:** By hand: move a node, Cmd+Q.
- **Upstream:** always asks.

### I3. Text typed in the node editor is lost when something else is clicked

High, likely. `inspector.rs:626` (`text`)

The text is only taken by the same field in the frame after it lost the focus. A click on another node, the Log tab or Compute changes what is drawn first, so the field goes back to its old value and Compute uses that. Follows from the order of drawing; to be tried in the running program.

- **Fix:** Keep node, attribute and text, and apply them whenever the field is gone, and before saving, computing, opening and closing.
- **Test:** With `egui_kittest`: type, click another node, look at the project.
- **Upstream:** applies it when the field is destroyed.

### I4. Closing the window a second time discards the changes

Medium, read. `app.rs:1773`, `:775`

The close is only stopped if no question is open. A second click on the close button while it is asked closes the window. A computation of a new project that cannot be saved leaves `pending` set, after which closing never asks.

- **Fix:** Stop the close whenever there are changes; clear `pending` if writing fails.
- **Test:** A function of (modified, pending), tested for each `Pending`.

### I5. "Compute" downloads what is missing, but does not compute

Medium, read. `app.rs:1192`, `downloading.rs:141`

For the whole graph the list of nodes is empty, which the downloads take for "asked for in the window". Computing from the menu of a node works.

- **Fix:** An `Option` or enum for what the question is for.
- **Test:** `ask(vec![], needed)`, finish the job: `Outcome::Compute`.

### I6. A computation that waits for a download starts in another project

Medium, read. `downloading.rs` (`waiting`), `app.rs:412` (`start`)

If another project is opened meanwhile, that one is saved, and its nodes of the same names are computed.

- **Fix:** Clear `waiting` and an open question in `start`.
- **Test:** Set `waiting`, call `start`, finish: `Outcome::Changed`.

### I7. Saving overwrites what another program changed

Medium, read. `app.rs:609` (`write`)

With a project open in two windows, the last to save wins without a word.

- **Fix:** Keep the time the file was changed, and ask if it differs.
- **Test:** Change the file after opening, then save: a question.
- **Upstream:** asks (`Application.qml`).

### I8. Changes to a `CameraInit` during an import are undone

Medium, read. `app.rs:935` (`imported`)

The import works on a copy and sets all viewpoints and intrinsics when it ends. If a computation was started, the import is thrown away.

- **Fix:** Refuse edits of that node meanwhile, or compare and run again.
- **Test:** An import whose project differs from the present one.
- **Upstream:** covers the window with a dialog.

### I9. Undo while a link is dragged can end the program

Low, read. `graph.rs:695`

The drag keeps the index of a node over frames: out of bounds if the node is gone.

- **Fix:** Keep the name, and end the drag if it is not found.
- **Test:** A canvas with a link of node 5 on a document of five.

### I10. A color with a letter that is not ASCII ends the program

Low, read. `shapes.rs:241` (`color`)

`#aéaaa` as a `userColor` is cut inside a character each time the node is selected.

- **Fix:** `None` unless all is ASCII.
- **Test:** `color("#aéaaa")` is `None`.

### I11. Values typed into several fields are undone together

Low, read. `history.rs:217`, `app.rs:511`

Changes join by gesture, which only the pointer ends.

- **Fix:** Join only if node and attribute are the same.
- **Test:** Two attributes without a pointer event: two entries.

### I12. A second import of as many images does not show its node

Low, read. `app.rs:968` (`imported`)

Whether the change was made is seen by the undo label, which is the same.

- **Fix:** `change` returns whether it was made.
- **Test:** Two imports of equal count.

### I13. The Shell view of a command keeps variables from being filled in

Low, read. `command.rs:73` (`quoted`)

`${ALICEVISION_SENSOR_DB}` is put in single quotes. "Copy" is right.

- **Fix:** Double quotes around such words; `%NAME%` on Windows.
- **Test:** `multiline` of a line with a variable.

### I14. An error while a project is read again after a computation is not shown

Low, read. `app.rs:1258` (`poll`)

The message is replaced in the next statement.

- **Fix:** Set the message of the computation first.
- **Test:** `poll` with a project file that is gone.

### I15. The features overlay may keep its old picture

Low, likely. `features.rs:660`

The key has the address of what was loaded, which can be the same again.

- **Fix:** A counter instead.
- **Test:** Two loads with a fixed address.

### I16. A 3D file changed while it is read is shown as it was before

Low, likely. `view3d.rs:851` (`add`)

`add` returns if the file is already being read.

- **Fix:** Mark it to be read once more.
- **Test:** `add` twice with a change in between.

### I17. The features overlay can wait for the next input

Low, read. `meshroom/src/features.rs:600` (`update`)

The thread asks for a new frame before it ends. That frame may still see it running, and nothing asks for another.

- **Fix:** Send the result through a channel and ask after that.
- **Test:** A thread that ends late: its result is shown without moving the mouse.

## Options of the programs (`plugins/alicevision`, `av-cli`)

### O1. Lists of numbers are refused if the first is negative

High, reproduced. `av-cli/src/lib.rs:99`; `meshing.rs:83`, `lidar_meshing.rs:32`, `sfm_transform.rs:93` and `:98`, `panorama_init.rs:91`

`--boundingBox "-1.5,0,..."` ends `meshing` and `lidarMeshing` with "unexpected argument '-1'", and so do `--manualTransform`, `--transformation` and `--nbViewsPerLine`. Meshroom writes them this way, so every box or shift to the left of the origin fails. `--name=value` works.

- **Fix:** A helper in `av-cli` for lists of numbers with `allow_hyphen_values(true)` and one value.
- **Test:** Parse the command lines of `all_nodes.json` with the programs' own commands.
- **Upstream:** takes the next word as the value.

### O2. An empty `--imagesFolder` is an error

Medium, reproduced. `texturing.rs:299`, `depth_map_estimation.rs:744`, `av-mvs/src/cameras.rs:288`

Meshroom passes `--imagesFolder ""` unless the folder is set or linked, and the programs then list the folder "". Shown for `depthMapEstimation`.

- **Fix:** Take an empty value for none.
- **Test:** Both programs with `--imagesFolder ""`.
- **Upstream:** uses the scene's images.

### O3. `imageProcessing` can overwrite the source images

Medium, reproduced. `image_processing.rs:482`

With `--keepImageFilename` and the output folder given as `.`, a photo was replaced by its processed version. The texts of the paths are compared. Meshroom gives absolute paths. [upstream-quirks.md](upstream-quirks.md) says that it is refused.

- **Fix:** Share `same_file` of `color_checker_correction.rs`, and compare with the sources of all views.
- **Test:** A relative folder and a link: exit code 1, the source unchanged.
- **Upstream:** no check.

### O4. `exportImages` and `exportAnimatedCamera` let images of one name overwrite each other

Medium, reproduced. `export_images.rs:474`, `export_animated_camera.rs:249`

Two views gave one file with `--namingMode keep` and with `frameid`, the default. Threads writing it at once can also fail. `viewid`, the default of Meshroom, is safe. `exportAnimatedCamera` has the same by reading.

- **Fix:** Collect the destinations first and refuse duplicates and sources.
- **Test:** Views `a/1.jpg` and `b/1.jpg`: two files or an error.
- **Upstream:** the same.

### O5. `checkerboardDetection --useAllSeeds` is on by default

Low, read. `checkerboard_detection.rs:48`

Slower, and other boards may be found than with upstream. Meshroom passes the value itself.

- **Fix:** Off by default.
- **Test:** Compare the defaults with `--help`.
- **Upstream:** off.

### O6. `exportImages --exportFullROD` can ask for any amount of memory

Low, likely. `export_images.rs:146`

Edges of a fisheye image that look 90 degrees or more to the side land far away or nowhere.

- **Fix:** Check that the points are finite, in front of the camera, and the size sensible.
- **Test:** A camera of 180 degrees and a pinhole target.

### O7. `panoramaInit --buildContactSheet` without `--config` says nothing

Low, read. `panorama_init.rs:368`

No sheet is made without the file of a panorama head.

- **Fix:** A warning.
- **Test:** Run it without `--config`.
- **Upstream:** the same.

### O8. The help of `--backend` has gaps in its text

Low, read. `programs/mod.rs:132` (`backend_argument`)

The text was joined without a line continuation, so runs of spaces are printed in five places.

- **Fix:** Join the lines.
- **Test:** No help text of a program has two spaces in a row.

## Images and scenes (`av-image`, `av-alembic`, `av-sfmdata`)

### S1. Nested transforms in an Alembic file are multiplied in the wrong order

High, read. `av-sfmdata/src/abc/external.rs:184`, `abc/read.rs:484` and `:492`

`importAlembic` and `sfmPoseInjecting` give wrong poses for a camera below a group if both have a transform. Matrices are for row vectors, so the world is child times parent; the code has parent times child.

- **Fix:** `multiply(&world, &all[index])`, and the same in `read.rs`.
- **Test:** A group at (10, 0, 0) with a camera turned by 90 degrees at (0, 0, 5): the center is (10, 0, 5).
- **Upstream:** the same.

### S2. Old `.abc` files with observations end the program

Medium, read. `av-sfmdata/src/abc/read.rs:655`

The identifiers of the visibilities have the name of the landmarks' and hide them, so `expect("added above")` fails. Only the first layout (`mvg_visibilityIds`).

- **Fix:** Another name, and bounds checked.
- **Test:** `from_archive` with that layout.
- **Upstream:** reads them.

### S3. A rig position without a pose gets one at the origin

Medium, read. `av-sfmdata/src/abc/read.rs:503`

A transform without operations is read as the identity, so views that were not found count as reconstructed after a round trip through `.abc`.

- **Fix:** No pose if the transform has no `.ops`.
- **Test:** Round trip of a rig without poses.
- **Upstream:** the same.

### S4. Several cameras in an Alembic file are mixed

Medium, read. `av-sfmdata/src/abc/external.rs:144`

All are kept by frame: the pose is that of the last, the lens that of the first.

- **Fix:** Identifiers for each camera, or one camera and a warning.
- **Test:** Two cameras of different pose and lens.
- **Upstream:** the same.

### S5. Damaged Alembic files end the program

Medium, read. `av-alembic/src/read.rs:164-276`, `av-sfmdata/src/abc/read.rs:392`, `:665`, `:720`, `abc/external.rs:198`

A group in itself recurses without end, a large number of samples or a large `mvg_subPoseId` asks for hundreds of GB, and arrays that are too short are read past their end.

- **Fix:** A limit on depth and counts, and `get` for the arrays.
- **Test:** Patch the bytes of a small archive: an error.

### S6. A full disk can leave cut off JPEG, PNG and TIFF files

Low, likely. `av-image/src/write.rs:460`, `:536`

The last buffer is written on drop, which ignores errors, also in the `image` crate. `write_rgb8` writes straight to the final name.

- **Fix:** Encode to memory or flush before the rename.
- **Test:** A nearly full disk image.

### S7. Panorama programs that fail leave their temporary file

Low, read. `av-image/src/strips.rs:67` (`StripWriter`)

There is no `Drop`, and the files can be gigabytes.

- **Fix:** `Drop` that ends the thread and removes the file.
- **Test:** Drop a writer after some rows.

### S8. Float TIFFs with an alpha do not say so

Low, read. `av-image/src/write.rs:565`

There is no `ExtraSamples` tag, so other programs guess what the fourth value is.

- **Fix:** Write them with the `tiff` crate and associated alpha.
- **Test:** `tiffinfo`.
- **Upstream:** writes the tag.

### S9. The kind of an image group is lost for a rig's views in `.abc`

Low, read. `av-sfmdata/src/abc/write.rs:568`

A sequence can come back as a set, which is then not smoothed.

- **Fix:** Pass the group as for other views.
- **Test:** Round trip of a rig in a sequence.
- **Upstream:** the same.

### S10. A `.sfm` with points but without views cannot be read

Low, read. `av-sfmdata/src/json/read.rs:501`

`convertSfMFormat --views 0 --structure 1` writes reference views that the reader refuses.

- **Fix:** Drop an unknown reference with a warning, in all formats.
- **Test:** Save without views, then load.
- **Upstream:** the same.

### S11. Damaged USD files can ask for any amount of memory

Low, read. `av-sfmdata/src/usd/read.rs:197`

One large `av:subPoseIds` sets the length of a list.

- **Fix:** Refuse identifiers beyond the number of children.
- **Test:** A `.usda` with 4000000000.

### S12. `importAlembic` puts frames before 0 into frame 0

Low, read. `av-sfmdata/src/abc/external.rs:186`

A negative time becomes 0 as `u32`: the run-up of an animation is lost, and frame 0 has the lens of its first frame.

- **Fix:** Skip them with a warning, or shift all frames.
- **Test:** A sampling that starts before 0.

## Matching and reconstruction (`av-robust`, `av-matching`, `av-sfm`)

### R1. LO-RANSAC can stop after one try

Medium, read. `av-robust/src/loransac.rs:155`

With 7 points per sample and about 0.5 % inliers or fewer, `1 - ratio^7` rounds to 1 and the number of tries becomes 0 instead of 4096. `featureMatching --geometricEstimator loransac` with a small `--geometricError` then loses pairs. In a simulation most runs stopped at 4 pixels or less, none at the default of 20. The comment there is wrong too.

- **Fix:** The most tries if the logarithm is 0.
- **Test:** A kernel of 7 samples whose first model fits 10 of 5000 points: more than one try.
- **Upstream:** the same formula, undefined there.

### R2. Points on a mesh are wrong for fisheye and 360 degree cameras

Medium, read. `av-sfm/src/triangulation.rs:258` (`point_on`)

The ray is made as for a pinhole. This concerns `sfmExpanding --meshFilename` and `sfmBootstrapping --method mesh` and `mesh_single`. Measured depths have the same (`point_at`), also upstream.

- **Fix:** `Intrinsic::back_project`. The bundle adjustment then also needs a check for `z <= 0`.
- **Test:** A box around such a camera: points come back where they were.
- **Upstream:** right (`toUnitSphere`).

### R3. Survey points and measured depths stay behind when a scene is moved

Medium, read. `av-sfm/src/align.rs:495` (`apply`)

`sfmTransform` and `sfmMerge --method from_landmarks` move poses and landmarks only. The next bundle adjustment works against the old places. Its effect on a run was not measured.

- **Fix:** Move survey and constraint points too, and scale the depths.
- **Test:** A scene with exact survey points: no residual after a move.
- **Upstream:** the same, but its merge has no survey points.

### R4. `--crossMatching` does nothing with `FAST_CASCADE_HASHING_L2`

Low, read. `av-matching/src/photometric.rs:237`

`fast_cascade` does not read the option, and there is no warning.

- **Fix:** Search the other way too, or warn.
- **Test:** Match two views both ways.
- **Upstream:** the same.

### R5. Merging by three pairs of landmarks gives the wrong message

Low, read. `av-sfm/src/merge.rs:182`

Three pass the check, but the estimation needs more than three: "no alignment" instead of too few.

- **Fix:** Ask for four.
- **Test:** `by_landmarks` with three pairs.

## Calibration and panoramas (`av-calibration`, `av-panorama`, `av-keyframe`)

### C1. A lens calibration is too strong on cropped images

Medium, read. `av-calibration/src/apply.rs:135`

The parameters are in half diagonals and are taken as they are for the smaller size: 19 % too much in the second order for 4000x2250 of 4000x3000. The offset is scaled as well.

- **Fix:** Convert the parameters to the new diagonal and keep the offset in pixels, or refuse the crop.
- **Test:** The same place undistorts alike with both.
- **Upstream:** the same.

### C2. `panoramaSeams` ends if a warped image shrinks to nothing

Low, read. `av-panorama/src/seams.rs:532` (`suitable_levels`)

With a very small `--maxWidth` a side becomes 0, and the number of levels overflows.

- **Fix:** 1 for sides below 10.
- **Test:** `suitable_levels(0)`.
- **Upstream:** undefined.

### C3. Lines of desqueezed images are fitted with the pixel aspect

Low, read. `av-calibration/src/lens/lines.rs:50`, `:95`

Heights are divided by a ratio that such images no longer have.

- **Fix:** One function for the ratio, 1 if desqueezed.
- **Test:** The same lines with ratio 1 and desqueezed.
- **Upstream:** the same.

### C4. Keyframes written as EXR lose the pixel aspect ratio

Low, read. `keyframe_selection.rs:332`, `av-image/src/write.rs:70`

Anamorphic images have square pixels afterwards.

- **Fix:** Write `pixelAspectRatio` into the header.
- **Test:** Keyframes of a sequence with ratio 2.
- **Upstream:** writes it.

### C5. The fit of an undistortion uses a center half a pixel off its model for odd sizes

Low, read. `av-calibration/src/undistortion.rs:69` (`Radial::evaluate`)

Derivatives are taken around half the size, `Undistortion::frame` cuts that to whole pixels. Only the steps of the solver are affected, not what it aims for.

- **Fix:** Take the center from `frame`.
- **Test:** Derivatives against differences for an image of 101 by 77.

## Depth maps and meshes (`av-mvs`, `av-fusecut`, `av-mesh`)

### D1. Meshing takes too many points

Medium, read. `av-fusecut/src/point_cloud.rs:495`

The step between pixels is worked out from the size of the depth maps, not of the images. At `--downscale 2` that is half the step, so four times the points, once a set is large enough that the step is above `--minStep`.

- **Fix:** Multiply by the square of the scale.
- **Test:** Compare the logged number of pixels and step with upstream's.
- **Upstream:** the size of the images.

### D2. `meshing --maskHelperPointsWeight` does nothing

Medium, read. `av-mvs/src/tiles.rs` (`TileMerge`), `av-fusecut/src/point_cloud.rs:947`

Helper points are put where a depth is -2, but the blended maps have -1 for masked pixels.

- **Fix:** Keep -2 where every tile has it.
- **Test:** `TileMerge` with -2.
- **Upstream:** keeps -2.

### D3. Texturing ends if no triangle lies whole in an image

Medium, read. `av-mesh/src/uvatlas.rs:341` (`unwrap_basic`)

Charts without a camera are skipped, but their triangles point to coordinate 0 of an empty list.

- **Fix:** `NoCharts` if no chart has a camera.
- **Test:** One camera and a triangle larger than its view.
- **Upstream:** reads past the end.

### D4. `depthMapFiltering` and `depthMapFill` refuse maps whose size does not divide

Medium, read. `depth_map_filtering.rs:187`, `plugins/depth-fill/src/program.rs:198`, `av-mvs/src/cameras.rs:234`

Maps are written rounded up, and expected rounded down, as with `--refineStepXY 2` on an odd width. [upstream-quirks.md](upstream-quirks.md) says that the size of the file is used.

- **Fix:** Take the size from the file.
- **Test:** Maps of odd images with `--refineStepXY 2`.
- **Upstream:** fails too.

### D5. Groups of helper points are joined from the wrong end

Low, read. `av-fusecut/src/mesher.rs:123`

If only one of two points is on the surface, they are joined if it is the lower one; upstream if the higher.

- **Fix:** Test both, as was meant.
- **Test:** Two helper points, one on the surface.
- **Upstream:** tests one point twice.

### D6. A similarity map of another size ends meshing

Low, read. `av-fusecut/src/point_cloud.rs:581`

Maps of two runs in one folder: out of bounds.

- **Fix:** Check the size, as for the map next to it.
- **Test:** A folder with two sizes.

### D7. GLB files above 4 GiB are written broken

Low, read. `av-mesh/src/formats/gltf.rs:317`

Lengths wrap around at 32 bits, from about 40 million triangles.

- **Fix:** An error that names another format.
- **Test:** The header with a large length.

### D8. OBJ files that are not UTF-8 cannot be read

Low, read. `av-mesh/src/filtering.rs:128`

One Latin-1 comment or name is enough.

- **Fix:** `from_utf8_lossy`, as for MTL.
- **Test:** An OBJ with the byte 0xE9.

### D9. Texture coordinates of an input mesh are refused only in OBJ

Low, read. `texturing.rs:386`

They are dropped without a word in GLB, FBX and PLY, and in an OBJ that is not UTF-8.

- **Fix:** Let `Mesh::read` say whether there were any.
- **Test:** Texture a GLB with coordinates.
- **Upstream:** keeps them.

### D10. `LSCM` and `ABF` ignore `--useUDIM`

Low, read. `av-mesh/src/unwrap.rs:22`

All pages lie in the first square. The warning that names the option is wrong.

- **Fix:** Add the page to the coordinates.
- **Test:** Two pages with a small texture.

## Other plugins, packages and builds

### T1. The nodal tracking templates do not use their masks

Medium, read. `tools/bundler/data/templates/nodalCameraTracking.mgt`, `nodalCameraTrackingWithoutCalibration.mgt`

`FeatureExtraction` looks for `png`, the segmentation writes `exr`, and a missing mask gives no warning: features on people are kept.

- **Fix:** `"maskExtension": "exr"` in both, and a warning if a masks folder lacks a mask.
- **Test:** For all templates: the extension is that which the segmentation writes.
- **Upstream:** the same.

### T2. The scene preview draws points that the camera does not see

Medium, read. `plugins/scene-preview/src/overlay.rs:143`

A distortion can turn round beyond the photo: with k1 = -0.2, a point 66 degrees to the side lands in the middle.

- **Fix:** Project with `av_camera::Visibility`.
- **Test:** k1 = -0.2 and the point (2.2, 0, 1): nothing drawn.

### T3. One NaN pixel empties an estimated depth map

Low, likely. `plugins/depth/src/picture.rs:46`, `plugins/segmentation/src/picture.rs:28`

`clamp` keeps NaN, the network spreads it, and all counts as sky.

- **Fix:** Turn NaN into 0.
- **Test:** A picture with one NaN: all values finite.

### T4. Files whose names differ only in case replace each other on macOS and Windows

Low, likely. `plugins/depth/src/program.rs:101`, `plugins/segmentation/src/program.rs:149`, `plugins/scene-preview/src/program.rs:215`

The check for equal names is exact.

- **Fix:** Compare in lower case.
- **Test:** `IMG_1.jpg` and `img_1.jpg`.

### T5. Bundling for macOS signs Cargo's own files

Low, likely. `tools/bundler/src/main.rs:474` (`put`)

Files are hard links, and signing writes into them.

- **Fix:** Copy what will be signed.
- **Test:** The checksum of `target/release/meshroom-worker` before and after.

### T6. `MESHROOM_<NAME>_CACHE` loses the folder per build on Windows

Low, read. `plugins/neural/src/gpu.rs:15`

Compiled GPU programs of an old build can be taken for those of the new one.

- **Fix:** Add the folder of the build there too.
- **Test:** The path with the variable set.

### T7. The nightly build runs a compiler it did not check

Low, read. `.github/workflows/nightly.yaml:111`

LLVM-MinGW is fetched without a checksum and links the installers.

- **Fix:** `--fail` and a pinned SHA-256.
- **Test:** A wrong sum stops the job.

### T8. A panic in a plugin's library ends the worker

Low, read. `meshroom-plugin/src/lib.rs:95`, `Cargo.toml:164`

`catch_unwind` is there to turn a panic into exit code 101, but release and nightly builds have `panic = "abort"`, where it has no effect. The node fails either way.

- **Fix:** Unwind in the profile of the libraries, or drop the promise.
- **Test:** A program that panics, run by a release build of the worker.

## Docs and comments that are wrong

| Where | What is so |
| --- | --- |
| `docs/agents/gaps.md`, "One GPU only" | several are used, as a later row says |
| `docs/agents/gaps.md`, "GPU computing across platforms: not started" | `av-depthmap` does it with CubeCL |
| `docs/agents/gaps.md`, "Surveys ... are refused" | `av-sfm/src/bundle.rs` uses them |
| `docs/agents/gaps.md`, "`--maxCoresAvailable` only affects" eight programs | 31 use it |
| `docs/agents/upstream-quirks.md`, `convertSfMFormat` "never passes the ancestors flag ... Kept" | the port exports them with the views |
| `docs/agents/upstream-quirks.md`, coordinates of the filtered mesh are "the shortest that reads back" | nine digits, as upstream |
| `docs/agents/upstream-quirks.md`, edges of a triangle cut three ways "are ordered by length" | by the corner they start at |
| `docs/agents/upstream-quirks.md` says nothing of a locked camera | its distortion is held as well (`av-sfm/src/bundle.rs:864`), unlike upstream |
| `av-sfm/src/score.rs:7`, "Finer grids weigh less per cell" | they weigh more |
| `tools/bundler/data/README.md`, node versions "have to match" | only the major ones |
| `tools/bundler/data/COPYING.md` | Hugging Face Transformers is missing; its notice is in the packages |

## What was not looked at

- The unit tests themselves, and the generated network in `plugins/segmentation/src/sam3`.
- Windows and Linux were judged by reading only, the interface was not run, and no GPU kernel was run for this.
- VLFeat's and OpenCV's sources were not compared line by line, nor were Ceres's; Grossberg's and Laguerre's curves were only read.
- SAM 3 and Depth Anything 3 were checked without their original code. Open: whether `--timeSlicing` should count the frames of the slice or of the video (`plugins/segmentation/src/video_program.rs:269`).
