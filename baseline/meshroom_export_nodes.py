"""Writes the descriptions of AliceVision's nodes, and of Meshroom's own that are ported, as the JSON files of `meshroom-core`.

    baseline/meshroom.sh export crates/meshroom-core/nodes

Declarative fields are copied. The lambdas in them are translated into the small
expression language of `meshroom-core`; what cannot be translated, and the Python
methods of a node, are listed in its file, so that nothing is dropped in silence.
"""

import ast
import inspect
import json
import logging
import math
import os
import sys

import meshroom.core
from meshroom.core import desc, initNodes, nodeVersion, pluginManager
from meshroom.core.graph import Graph
from meshroom.core.node import Node

logging.getLogger().setLevel(logging.ERROR)


class Untranslatable(Exception):
    pass


# Lambdas that call a helper function of their module, translated by hand.
_IMAGES = ("output + '/' + ('<FILESTEM>' if keepImageFilename else '<VIEW_ID>')"
           " + (('.' + extension) if extension else '.*')")
_CHECKED = "(('.' + extension) if extension else '.*')"
MANUAL = {
    ("ExportImages", "undistorted"):
        "'{nodeCacheFolder}/' + ('<VIEW_ID>' if namingMode == 'viewid' else "
        "('<FRAME_ID>' if namingMode == 'frameid' else '<FILESTEM>')) + '.{outputFileTypeValue}'",
    # An SfMData file, an image or pattern, or a folder, as input.
    ("ColorCheckerCorrection", "outputImages"):
        "('{nodeCacheFolder}/' + ('<FILESTEM>' if keepImageName else '<VIEW_ID>') + " + _CHECKED + ")"
        " if (extension(input) in ['.abc', '.sfm', '.usda']) else ("
        "('{nodeCacheFolder}/' + withoutExtension(name(input))"
        " + (('.' + extension) if extension else extension(input)))"
        " if extension(input) else ("
        "('{nodeCacheFolder}/' + name(input) + " + _CHECKED + ") if ('*' in name(input))"
        " else ('{nodeCacheFolder}/*' + " + _CHECKED + ")))",
    ("ImageProcessing", "outputImages"): _IMAGES,
}

# Meshroom's own nodes that are ported too; the others are Python code only.
OWN = {"CopyFiles", "InputFile"}

_sources = {}


def lambda_tree(function):
    """The syntax tree of a lambda, found in the source file by its line and code."""
    code = function.__code__
    path = code.co_filename
    if path not in _sources:
        with open(path, encoding="utf-8") as source:
            _sources[path] = ast.parse(source.read())
    found = [n for n in ast.walk(_sources[path])
             if isinstance(n, ast.Lambda) and n.lineno == code.co_firstlineno]
    if len(found) > 1:
        def compiled(node):
            outer = compile(ast.Expression(node), path, "eval")
            return next(c for c in outer.co_consts if inspect.iscode(c))
        found = [n for n in found
                 if (compiled(n).co_names, compiled(n).co_consts) == (code.co_names, code.co_consts)]
    if not found:
        raise Untranslatable("no lambda found in the source")
    return found[0]


def literal(value):
    if value is True:
        return "true"
    if value is False:
        return "false"
    if value is None:
        return "none"
    if isinstance(value, str):
        return "'" + value.replace("\\", "\\\\").replace("'", "\\'").replace("\n", "\\n") + "'"
    if isinstance(value, (int, float)):
        return repr(value)
    raise Untranslatable(f"constant {value!r}")


def attribute_path(node, parameter):
    """`node.a.b.value` as `a.b`, and `node.a.b.enabled` as `enabled(a.b)`."""
    names = []
    while isinstance(node, ast.Attribute):
        names.append(node.attr)
        node = node.value
    if not (isinstance(node, ast.Name) and node.id == parameter):
        raise Untranslatable("not an attribute of the node")
    names.reverse()
    if names[:1] == ["node"]:
        names = names[1:]
    if len(names) >= 2 and names[-1] == "value":
        return ".".join(names[:-1])
    if len(names) >= 2 and names[-1] == "enabled":
        return f"enabled({'.'.join(names[:-1])})"
    raise Untranslatable("not an attribute's value")


COMPARISONS = {ast.Eq: "==", ast.NotEq: "!=", ast.Lt: "<", ast.LtE: "<=", ast.Gt: ">",
               ast.GtE: ">=", ast.In: "in", ast.NotIn: "not in", ast.Is: "==",
               ast.IsNot: "!="}


def translate(node, parameter):
    def sub(child):
        text = translate(child, parameter)
        simple = isinstance(child, (ast.Constant, ast.Attribute, ast.Call, ast.List, ast.Tuple,
                                    ast.Subscript))
        return text if simple else f"({text})"

    if isinstance(node, ast.Constant):
        return literal(node.value)
    if isinstance(node, ast.Attribute):
        return attribute_path(node, parameter)
    if isinstance(node, (ast.List, ast.Tuple)):
        return "[" + ", ".join(translate(e, parameter) for e in node.elts) + "]"
    if isinstance(node, ast.Compare) and len(node.ops) == 1 and type(node.ops[0]) in COMPARISONS:
        return f"{sub(node.left)} {COMPARISONS[type(node.ops[0])]} {sub(node.comparators[0])}"
    if isinstance(node, ast.BoolOp):
        operator = " and " if isinstance(node.op, ast.And) else " or "
        return operator.join(sub(v) for v in node.values)
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.Not):
        return f"not {sub(node.operand)}"
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Add):
        return f"{sub(node.left)} + {sub(node.right)}"
    if isinstance(node, ast.IfExp):
        return f"{sub(node.body)} if {sub(node.test)} else {sub(node.orelse)}"
    if isinstance(node, ast.Call):
        function = ast.unparse(node.func)
        if (isinstance(node.func, ast.Attribute) and node.func.attr == "startswith"
                and len(node.args) == 1):
            return f"startswith({sub(node.func.value)}, {sub(node.args[0])})"
        if function == "os.path.basename":
            return f"name({sub(node.args[0])})"
        # pathlib.Path(x).suffix.lower()
        if function.startswith("pathlib.Path(") and function.endswith(".suffix.lower"):
            return f"lower(extension({sub(node.func.value.value.args[0])}))"
    # os.path.splitext(x)[0] and [1]
    if (isinstance(node, ast.Subscript) and isinstance(node.value, ast.Call)
            and ast.unparse(node.value.func) == "os.path.splitext"):
        function = {0: "withoutExtension", 1: "extension"}[node.slice.value]
        return f"{function}({sub(node.value.args[0])})"
    raise Untranslatable(ast.unparse(node))


class Exporter:
    def __init__(self, name):
        self.name = name
        self.unsupported = []

    def expression(self, function, where):
        if (self.name, where) in MANUAL:
            return MANUAL[(self.name, where)]
        try:
            if function.__name__ != "<lambda>":
                raise Untranslatable(f"function {function.__name__}")
            tree = lambda_tree(function)
            return translate(tree.body, tree.args.args[0].arg)
        except Untranslatable as error:
            self.unsupported.append(f"{where}: {error}")
            return None

    def attribute(self, d, where):
        out = {"type": type(d).__name__, "name": d.name}

        def put(key, value, default):
            if value != default:
                out[key] = value

        def evaluated(key, value, default):
            if callable(value):
                out[key + "Expr"] = self.expression(value, where)
            else:
                put(key, value, default)

        put("label", d.label, None)
        put("description", d.description, None)
        put("advanced", d.advanced, False)
        put("semantic", d.semantic, "")
        put("visible", d.visible, True)
        put("exposed", d.exposed, False)
        evaluated("enabled", d.enabled, True)
        evaluated("commandLineGroup", d.commandLineGroup, "allParams")

        if isinstance(d, desc.GroupAttribute):
            out["items"] = [self.attribute(item, f"{where}.{item.name}") for item in d.items]
            put("joinChar", d.joinChar, " ")
            put("brackets", d.brackets, None)
            put("invalidate", bool(d.invalidate), True)
            return out
        if isinstance(d, desc.ListAttribute):
            out["elementDesc"] = self.attribute(d.elementDesc, f"{where}.{d.elementDesc.name}")
            put("joinChar", d.joinChar, " ")
            put("uidIgnoreValueIfEmpty", d._uidIgnoreValueIfEmpty, False)
            put("invalidate", bool(d.invalidate), True)
            return out

        put("invalidate", bool(d.invalidate), True)
        # NaN, which JSON has no word for, is only the default of keyable shapes.
        if not (isinstance(d.value, float) and not math.isfinite(d.value)):
            evaluated("value", d.value, None)
        put("uidIgnoreValue", getattr(d, "_uidIgnoreValue", None), None)
        put("keyable", d.keyable, False)
        put("keyType", d.keyType, None)
        if d.validators:
            out["validators"] = [type(v).__name__ for v in d.validators]
        value_range = getattr(d, "range", None)
        if value_range:
            out["range"] = list(value_range)
        if getattr(d, "_autoValue", None) is not None:
            out["autoValue"] = d._autoValue
            out["autoLabel"] = d._autoLabel
        if isinstance(d, desc.ChoiceParam):
            if callable(getattr(d, "_values", None)):
                self.unsupported.append(f"{where}: values computed in Python")
            else:
                out["values"] = list(d.values)
            put("exclusive", d.exclusive, True)
            put("joinChar", d.joinChar, " ")
        return out

    def size(self, size):
        kind = type(size).__name__
        if kind == "StaticNodeSize":
            return {"static": size._size}
        simple = {"DynamicNodeSize": "dynamic", "DynamicViewsSize": "views",
                  "DynamicReconstructedViewsSize": "reconstructedViews"}
        if kind in simple:
            return {simple[kind]: size._param}
        if kind == "MultiDynamicNodeSize":
            return {"multiDynamic": list(size._params)}
        # The sizes of `parallelization.py` and of single nodes, which
        # `meshroom-core` computes as they do.
        named = {"DynamicJsonListSize": "jsonList", "DynamicDirectorySize": "imagesInFolder",
                 "KeyframeSelectionNodeSize": "keyframes", "MaskProcessingNodeSize": "largestLinked",
                 "MergeNodeSize": "sumOfLinked", "Split360InputNodeSize": "split360"}
        if kind in named:
            return {named[kind]: size._params if hasattr(size, "_params") else size._param}
        if kind == "DynamicDividedViewsSize":
            return {"dividedViews": [size._param, size._divider]}
        self.unsupported.append(f"size: {kind}")
        return None

    def node(self, cls):
        out = {"name": self.name, "version": nodeVersion(cls)}
        out["category"] = cls.category
        documentation = getattr(cls, "documentation", "") or cls.__doc__
        if documentation:
            out["documentation"] = inspect.cleandoc(documentation)
        if issubclass(cls, desc.AVCommandLineNode):
            out["kind"] = "aliceVision"
        elif issubclass(cls, desc.CommandLineNode):
            out["kind"] = "commandLine"
        else:
            out["kind"] = "python"
        # What the status files say of the node, and whether it is computed.
        out["mrNodeType"] = cls._mrNodeType.name
        color = getattr(cls, "color", "")
        if color:
            out["color"] = color
        if out["kind"] != "python":
            command = inspect.getattr_static(cls, "commandLine")
            if callable(command):
                self.unsupported.append("commandLine: a function")
            else:
                out["commandLine"] = command
            if cls.commandLineRange:
                out["commandLineRange"] = cls.commandLineRange
        if cls.size is not None:
            out["size"] = self.size(cls.size)
        parallel = cls.parallelization
        if parallel is not None:
            out["parallelization"] = {"blockSize": parallel.blockSize,
                                      "staticNbBlocks": parallel.staticNbBlocks}
        methods = set()
        for base in cls.__mro__:
            if base.__module__.startswith("meshroom.core."):
                break
            methods.update(k for k, v in vars(base).items()
                           if (inspect.isfunction(v) or isinstance(v, (classmethod, staticmethod)))
                           and k != "__init__")
        if methods:
            out["pythonMethods"] = sorted(methods)
        out["inputs"] = [self.attribute(d, d.name) for d in cls.inputs]
        out["outputs"] = [self.attribute(d, d.name) for d in cls.outputs]
        # What a project file stores about the type, as a new node of it has it.
        # A value computed from other attributes follows the node in a project;
        # `meshroom-core` works those out again.
        try:
            described = Graph("").addNewNode(self.name).getNodeDescription()
        except ImportError as error:
            # The update of some nodes needs bindings that the baseline has not;
            # outside a graph, a node is not updated.
            print(f"{self.name}: described outside a graph ({error})")
            described = Node(self.name).getNodeDescription()
        out["fileDescription"] = {"inputs": described["inputs"], "outputs": described["outputs"]}
        if self.unsupported:
            out["unsupported"] = self.unsupported
        return out


def main(directory):
    initNodes()
    os.makedirs(directory, exist_ok=True)
    providers = pluginManager.getNodeDescProviders()
    incomplete = []
    for name, provider in sorted(providers.items()):
        cls = provider.nodeDescClass
        if name not in OWN and "share/meshroom" not in inspect.getfile(cls).replace(os.sep, "/"):
            continue
        out = Exporter(name).node(cls)
        if "unsupported" in out:
            incomplete.append(f"{name}: {'; '.join(out['unsupported'])}")
        with open(os.path.join(directory, f"{name}.json"), "w", encoding="utf-8") as file:
            json.dump(out, file, indent=1, ensure_ascii=False, allow_nan=False)
            file.write("\n")
    for line in incomplete:
        print(line)
    print(f"wrote {len(os.listdir(directory))} files, {len(incomplete)} with untranslated parts")


if __name__ == "__main__":
    main(sys.argv[1])
