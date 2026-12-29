"""Edits projects through upstream Meshroom's interface layer and records what it
saves, for the editing tests of `meshroom-core`.

    baseline/meshroom.sh edits crates/meshroom-core/tests/data/edits

Each scenario starts from the photogrammetry pipeline as a new project, saved
as `<name>.start.mg`, applies the edits of `<name>.edits.json` with `UIGraph`,
as the interface does, and saves `<name>.saved.mg`. No value names a file of
this machine, so the results hold anywhere.
"""

import json
import logging
import os
import shutil
import sys

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QCoreApplication, QPoint

import meshroom
from meshroom.common import Backend

# The interface's models, as the application sets them up.
meshroom.setupEnvironment(backend=Backend.PYSIDE)

import meshroom.core
from meshroom.core import initNodes, initPipelines
from meshroom.ui import commands
from meshroom.ui.graph import UIGraph

logging.disable(logging.CRITICAL)


class NoTasks:
    """Nothing is computed here: upstream's task manager starts a thread, which
    PySide 6.12 refuses to connect as it is written."""

    def __getattr__(self, name):
        return lambda *args, **kwargs: None

# The edits: each is [operation, arguments...]. Nodes and attributes are named
# as in the file: "Node.attribute", items of lists and groups as "a[0].b".
SCENARIOS = {
    "nothing": [],
    "values": [
        ["set", "FeatureExtraction_1.describerPreset", "high"],
        ["set", "FeatureExtraction_1.describerTypes", ["dspsift", "akaze"]],
        ["set", "FeatureExtraction_1.forceCpuExtraction", False],
        ["set", "FeatureMatching_1.distanceRatio", 0.6],
        ["set", "FeatureMatching_1.maxIteration", 1234],
        ["set", "ImageMatching_1.method", "Exhaustive"],
        ["set", "Meshing_1.estimateSpaceMinObservationAngle", 25],
        ["set", "Texturing_1.label", "My texturing"],
        ["set", "Texturing_1.comment", "A comment\non two lines"],
        ["set", "Texturing_1.color", "#3f51b5"],
        ["reset", "FeatureMatching_1.maxIteration"],
    ],
    "lists": [
        ["append", "CameraInit_1.viewpoints", {"viewId": 11, "poseId": 11, "path": "/images/a.jpg"}],
        ["append", "CameraInit_1.viewpoints", {"viewId": 12, "poseId": 12, "path": "/images/b.jpg"}],
        ["append", "CameraInit_1.viewpoints"],
        ["set", "CameraInit_1.viewpoints[2].path", "/images/c.jpg"],
        ["remove", "CameraInit_1.viewpoints[0]"],
        ["append", "CameraInit_1.intrinsics", {"intrinsicId": 5, "width": 4000, "height": 3000}],
        ["set", "CameraInit_1.intrinsics[0].principalPoint.x", 3.5],
    ],
    "nodes": [
        ["add", "SfMTransform", [800, 300]],
        ["add", "SfMTransform", [1000, 300]],
        ["connect", "SfMExpanding_1.output", "SfMTransform_2.input"],
        ["move", "SfMTransform_2", [900, 450]],
        ["set", "SfMTransform_2.method", "manual"],
        ["remove_nodes", ["SfMTransform_3"]],
        ["remove_nodes", ["ImageMatching_1"]],
    ],
    "edges": [
        # What a link leaves: the default, the value linked, or the value before.
        ["set", "FeatureExtraction_1.describerTypes", ["akaze"]],
        ["disconnect", "FeatureMatching_1.describerTypes"],
        ["set", "SfMTransform_1.randomSeed", 42],
        ["connect", "FeatureMatching_1.randomSeed", "SfMTransform_1.randomSeed"],
        ["disconnect", "SfMTransform_1.randomSeed"],
        ["connect", "FeatureExtraction_1.input", "FeatureMatching_1.input"],
        ["add", "SfMMerge", [1200, 300]],
        ["connect", "SfMExpanding_1.output", "SfMMerge_1.inputs"],
        ["connect", "SfMBootStrapping_1.output", "SfMMerge_1.inputs"],
        ["disconnect", "SfMMerge_1.inputs[0]"],
    ],
    # Outputs whose value depends on inputs, and the stored descriptions.
    "outputs": [
        ["connect", "SfMBootStrapping_1.output", "SfMTransform_1.input"],
        ["set", "Texturing_1.colorMapping.colorMappingFileType", "png"],
        ["add", "SfMTransform", [800, 300]],
    ],
    "duplicate": [
        ["duplicate", ["FeatureMatching_1"]],
        ["duplicate_from", ["Meshing_1"]],
        ["remove_from", ["Texturing_1"]],
    ],
    # Links between the nodes copied stay, those to others do not; a list loses such items.
    "paste": [
        ["set", "FeatureMatching_1.label", "Copied"],
        ["copy", ["Texturing_1", "FeatureMatching_1", "TracksBuilding_1", "FeatureExtraction_1"]],
        ["paste", [500, 700]],
        ["remove_nodes", ["TracksBuilding_1"]],
        ["paste", [501, 1200]],
        ["paste_text", '{"CameraInit_7": {"nodeType": "CameraInit", "version": "13.0"}}', [10, 20]],
    ],
    "arrange": [
        ["align_horizontally", ["Meshing_1", "DepthMap_1", "FeatureMatching_1"]],
        # Apart in height: the port moves nodes that would cover each other.
        ["move", "CameraInit_1", [0, 400]],
        ["align_vertically", ["CameraInit_1", "Texturing_1"]],
        ["color", ["Meshing_1", "Texturing_1"], "#02627E"],
        ["color", ["Texturing_1"], ""],
    ],
    "layout": [
        ["remove_nodes", ["ImageMatching_1"]],
        ["layout"],
    ],
}


CLIPBOARD = [""]


def select(ui, names):
    ui.selectNodes([ui.graph.node(n) for n in names])


def attribute(ui, name):
    node, path = name.split(".", 1)
    node = ui.graph.node(node)
    root = path.split(".")[0].split("[")[0]
    if node.hasAttribute(root):
        return node.attribute(path)
    return node.internalAttribute(path)


def apply(ui, edit):
    graph = ui.graph
    operation, *args = edit
    if operation == "set":
        ui.setAttribute(attribute(ui, args[0]), args[1])
    elif operation == "reset":
        ui.resetAttribute(attribute(ui, args[0]))
    elif operation == "append":
        target = attribute(ui, args[0])
        ui.push(commands.ListAttributeAppendCommand(graph, target, args[1] if len(args) > 1 else None))
    elif operation == "remove":
        ui.removeAttribute(attribute(ui, args[0]))
    elif operation == "add":
        from meshroom.core.node import Position
        ui.addNewNode(args[0], position=Position(*args[1]))
    elif operation == "move":
        from meshroom.core.node import Position
        ui.moveNode(graph.node(args[0]), Position(*args[1]))
    elif operation == "connect":
        ui.addEdge(attribute(ui, args[0]), attribute(ui, args[1]))
    elif operation == "disconnect":
        ui.removeEdge(graph.edge(attribute(ui, args[0])))
    elif operation == "remove_nodes":
        ui.removeNodes([graph.node(n) for n in args[0]])
    elif operation == "remove_from":
        ui.removeNodesFrom([graph.node(n) for n in args[0]])
    elif operation == "duplicate":
        ui.duplicateNodes([graph.node(n) for n in args[0]])
    elif operation == "duplicate_from":
        ui.duplicateNodesFrom([graph.node(n) for n in args[0]])
    elif operation == "copy":
        select(ui, args[0])
        CLIPBOARD[0] = ui.getSelectedNodesContent()
    elif operation == "paste":
        ui.pasteNodes(CLIPBOARD[0], QPoint(*args[0]))
    elif operation == "paste_text":
        ui.pasteNodes(args[0], QPoint(*args[1]))
    elif operation == "align_horizontally":
        select(ui, args[0])
        ui.alignHorizontally()
    elif operation == "align_vertically":
        select(ui, args[0])
        ui.alignVertically()
    elif operation == "color":
        select(ui, args[0])
        ui.setSelectedNodesColor(args[1])
    elif operation == "layout":
        ui.layout.reset()
    else:
        raise ValueError(operation)


def text(path):
    with open(path, encoding="utf-8") as file:
        return file.read()


def main(directory):
    QCoreApplication([])
    initNodes()
    initPipelines()
    template = meshroom.core.pipelineTemplates["photogrammetry"]
    os.makedirs(directory, exist_ok=True)
    for name, edits in SCENARIOS.items():
        ui = UIGraph(commands.UndoStack(), NoTasks())
        ui.initFromTemplate(template)
        start = os.path.join(directory, f"{name}.start.mg")
        ui.graph.save(start, setupProjectFile=False)
        # Edited as read back, as the port starts from the file.
        ui = UIGraph(commands.UndoStack(), NoTasks())
        ui.loadGraph(start)
        ui.graph.cacheDir = ""
        for edit in edits:
            apply(ui, edit)
        ui.graph.save(os.path.join(directory, f"{name}.saved.mg"), setupProjectFile=False)
        if any(edit[0] == "copy" for edit in edits):
            with open(os.path.join(directory, f"{name}.clipboard.json"), "w", encoding="utf-8") as file:
                file.write(CLIPBOARD[0])
        with open(os.path.join(directory, f"{name}.edits.json"), "w", encoding="utf-8") as file:
            json.dump(edits, file, indent=1)
            file.write("\n")
        print(name, len(edits), "edits")
    # Loading a project makes its cache folder.
    shutil.rmtree(os.path.join(directory, "MeshroomCache"), ignore_errors=True)


if __name__ == "__main__":
    main(sys.argv[1])
