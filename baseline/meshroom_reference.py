"""Builds a graph with every AliceVision node type in upstream Meshroom and records
what it computes, for the tests of `meshroom-core`.

    baseline/meshroom.sh reference crates/meshroom-core/tests/data

Each type appears three times: as added, with every value changed, and with its
inputs linked. No value names a file of this machine, so the results hold anywhere.
Meshroom's own nodes that are ported go to files of their own (`own_nodes`).
"""

import inspect
import json
import logging
import os
import sys
import tempfile

import meshroom.core
from meshroom_export_nodes import OWN
from meshroom.core import desc, initNodes, pluginManager
from meshroom.core.graph import Graph
from meshroom.core.node import CompatibilityNode

logging.disable(logging.CRITICAL)

# Values for the variables that file parameters refer to.
ENVIRONMENT = {
    "ALICEVISION_SENSOR_DB": "/data/sensors.db",
    "ALICEVISION_VOCTREE": "/data/tree",
    "ALICEVISION_LENS_PROFILE_INFO": "",
    "ALICEVISION_COLOR_PROFILE_DB": "/data/colors",
    "ALICEVISION_COLORCHARTDETECTION_MODEL_FOLDER": "/data/charts",
    "ALICEVISION_SPHERE_DETECTION_MODEL": "/data/spheres.onnx",
}
# No -0.0: upstream reads it back as a default of 0.0 (docs/agents/upstream-quirks.md).
FLOATS = [1e-05, 1e+16, -1.5, 0.1 + 0.2, 123456.789, 2.5e-07]


class Changer:
    """A value unlike the default for every kind of parameter."""

    def __init__(self):
        self.count = 0
        self.in_list = False

    def next(self):
        self.count += 1
        return self.count

    def value(self, d):
        if isinstance(d, desc.GroupAttribute):
            return {item.name: self.value(item) for item in d.items
                    if (type(item).__name__ in SIMPLE and not item.keyable)
                    or isinstance(item, desc.GroupAttribute)}
        if isinstance(d, desc.ListAttribute):
            if type(d.elementDesc).__name__ not in SIMPLE and not isinstance(d.elementDesc, desc.GroupAttribute):
                return []
            self.in_list = True
            items = [self.value(d.elementDesc) for _ in range(2)]
            self.in_list = False
            return items
        n = self.next()
        if isinstance(d, desc.ChoiceParam):
            values = list(d.values) or [d.value]
            if d.exclusive:
                return values[n % len(values)]
            return [values[(n + i) % len(values)] for i in range(min(n % 3, len(values)))]
        if isinstance(d, desc.BoolParam):
            return not d.value
        if isinstance(d, desc.IntParam):
            return n * 7 - 20
        if isinstance(d, desc.FloatParam):
            return FLOATS[n // 2 % len(FLOATS)] if n % 2 else n + 0.5
        if isinstance(d, desc.File):
            return ["/data/a b//./c/../d%d.sfm", "rel/é%d.json", "", "/data/x%d/"][n % 4].replace("%d", str(n))
        # Braces only in lists: output paths built from a name with them keep an
        # old value upstream (docs/agents/upstream-quirks.md).
        strings = ["x y %d", "it's \"%d\"", "é\n%d", ""]
        if self.in_list:
            strings += ["{no such}%d", "{%d"]
        return strings[n % len(strings)].replace("%d", str(n))


SIMPLE = {"File", "BoolParam", "IntParam", "FloatParam", "StringParam", "ChoiceParam"}


def has_keys(d):
    inner = getattr(d, "items", None) if isinstance(d, desc.GroupAttribute) else None
    if isinstance(d, desc.ListAttribute):
        inner = [d.elementDesc]
    return d.keyable if inner is None else any(has_keys(item) for item in inner)


def set_keys(attribute, changer):
    """Gives keyable attributes, which shapes have inside, values for two views."""
    if attribute.keyable:
        for key in ("10", "9"):
            flag = isinstance(attribute.desc, desc.BoolParam)
            value = bool(changer.next() % 2) if flag else FLOATS[changer.next() % len(FLOATS)]
            attribute.keyValues.add(key, value)
    elif isinstance(attribute.desc, desc.GroupAttribute):
        for item in attribute.value:
            set_keys(item, changer)


def family(attribute):
    """Attributes of one family can be linked to each other."""
    d = attribute.desc
    kind = type(d).__name__
    if kind == "ListAttribute":
        return (kind, type(d.elementDesc).__name__, getattr(d.elementDesc, "exclusive", None))
    # One choice and several choices do not mix.
    return (kind, getattr(d, "exclusive", None))


def change(node, names):
    changer = Changer()
    for attribute in node.nodeDesc.inputs:
        if attribute.keyable or (type(attribute).__name__ not in SIMPLE
                                 and not isinstance(attribute, (desc.GroupAttribute, desc.ListAttribute))):
            continue
        try:
            node.attribute(attribute.name).value = changer.value(attribute)
        except Exception as error:
            print(f"{node.name}.{attribute.name}: {error}", file=sys.stderr)


def link(node, sources):
    """Links each input to an attribute of the same kind of an earlier node."""
    for attribute in node.attributes:
        if attribute.isOutput or attribute.keyable:
            continue
        key = family(attribute)
        if key[0] == "ListAttribute":
            element = key[1]
            if sources.get(key):
                sources[key].pop(0).connectTo(attribute)
            elif element in ("File", "StringParam", "IntParam", "FloatParam") and sources.get((element, None)):
                attribute.append(None)
                sources[(element, None)][-1].connectTo(attribute.at(0))
        elif key[0] in SIMPLE and sources.get(key):
            source = sources[key].pop(0)
            try:
                source.connectTo(attribute)
            except Exception as error:
                print(f"{node.name}.{attribute.name}: {error}", file=sys.stderr)


def command(node):
    """`CommandLineNode.buildCommandLine` before chunks and limits."""
    if not isinstance(node.nodeDesc, desc.CommandLineNode):
        return None
    try:
        variables = dict(node.createCmdLineVars())
        variables.setdefault("allParams", "")
        return node.nodeDesc.commandLine.format(**node._expVars, **node._staticExpVars, **variables)
    except Exception as error:
        print(f"{node.name}: {error!r}", file=sys.stderr)
        return None


def main(directory):
    os.environ.update(ENVIRONMENT)
    initNodes()
    types = sorted(name for name, provider in pluginManager.getNodeDescProviders().items()
                   if "share/meshroom" in inspect.getfile(provider.nodeDescClass))
    record(directory, "all_nodes", types)
    record(directory, "own_nodes", sorted(OWN))


def record(directory, base, types):
    # The LDR to HDR nodes' `update` hooks count the brackets with C++ bindings,
    # which the baseline does not build; the tests leave these nodes out.
    for name in types:
        cls = pluginManager.getNodeDescProvider(name).nodeDescClass
        if "update" in vars(cls):
            cls.update = classmethod(lambda cls, node: None)
    graph = Graph("")
    for name in types:
        graph.addNewNode(name, name=f"{name}_1")
    for name in types:
        change(graph.addNewNode(name, name=f"{name}_2"), types)
    # Keyable values alone, as changing other values can disable them.
    for name in types:
        inputs = pluginManager.getNodeDescProvider(name).nodeDescClass.inputs
        if not any(has_keys(d) for d in inputs):
            continue
        node = graph.addNewNode(name, name=f"{name}_4")
        changer = Changer()
        for attribute in node.attributes:
            if not attribute.isInput or attribute.root is not None:
                continue
            if type(attribute.desc).__name__ == "ShapeList":
                attribute.append(None)
                for item in attribute.value:
                    set_keys(item, changer)
            else:
                set_keys(attribute, changer)
    # Attributes to link to: outputs first, then inputs of the changed nodes.
    for name in types:
        node = graph.addNewNode(name, name=f"{name}_3")
        sources = {}
        for other in (graph.node(f"{t}_2") for t in types[types.index(name) - 3:types.index(name)]):
            for attribute in other.attributes:
                # A link to a disabled attribute takes over an old value upstream.
                if not attribute.keyable and attribute.enabled:
                    sources.setdefault(family(attribute), []).append(attribute)
        link(node, sources)
    graph.update()

    with tempfile.TemporaryDirectory() as temporary:
        path = os.path.join(temporary, "graph.mg")
        graph.save(path, setupProjectFile=False)
        # Read it back: what a node holds after editing can depend on the edits
        # made before, such as the value of an output that has been disabled.
        graph = Graph("")
        graph.load(path)
        graph.cacheDir = ""
        graph.update()
        with open(path, encoding="utf-8") as file:
            project = json.load(file)
        # Only needed by Meshroom to open nodes it does not know.
        project["nodeDescriptions"] = {}
    # The graph is given no cache folder, so that no path of this machine gets in.
    assert graph.cacheDir == "", graph.cacheDir
    # Upstream replaces a node whose file does not match its description by one
    # rebuilt from the file; those are not comparable.
    nodes = {}
    for node in graph.nodes:
        if isinstance(node, CompatibilityNode):
            print(f"left out: {node.name}, {node.issue.name}")
        else:
            nodes[node.name] = {"uid": node._uid, "command": command(node)}
    expected = {"environment": ENVIRONMENT, "nodes": nodes}
    os.makedirs(directory, exist_ok=True)
    for file_name, content in ((f"{base}.mg", project), (f"{base}.json", expected)):
        with open(os.path.join(directory, file_name), "w", encoding="utf-8") as file:
            # As Meshroom saves: no trailing newline.
            json.dump(content, file, indent=4)
    print(f"{len(graph.nodes)} nodes")


if __name__ == "__main__":
    main(sys.argv[1])
