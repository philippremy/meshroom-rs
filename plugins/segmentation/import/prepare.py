"""Prepares an ONNX file for onnx2burn: python prepare.py IN.onnx OUT.onnx

- Half precision becomes full: the importer mixes them up otherwise.
- The nodes are sorted: PyTorch's exporter does not always write them in order.
- The batch size is 1, and every tensor's shape is written down.
- Small constants, such as shapes, are worked out, and with them which branch is taken.
Weights are left as they are, so that they can be found again in Meta's file."""
import heapq, sys, collections
import numpy as np, onnx, onnxruntime
from onnx import TensorProto, numpy_helper

# Results with more numbers than this stay computed by the model.
SMALL = 256
RANDOM = {"RandomNormal", "RandomUniform", "RandomNormalLike", "RandomUniformLike"}
HALF, FULL = TensorProto.FLOAT16, TensorProto.FLOAT


def full(tensor):
    if tensor.data_type == HALF:
        name = tensor.name
        tensor.CopyFrom(numpy_helper.from_array(numpy_helper.to_array(tensor).astype(np.float32), name))


def convert(graph):
    for tensor in graph.initializer:
        full(tensor)
    del graph.value_info[:]
    for value in [*graph.input, *graph.output]:
        if value.type.tensor_type.elem_type == HALF:
            value.type.tensor_type.elem_type = FULL
    for node in graph.node:
        for attribute in node.attribute:
            if attribute.type == attribute.TENSOR:
                full(attribute.t)
            elif attribute.type == attribute.GRAPH:
                convert(attribute.g)
            elif node.op_type == "Cast" and attribute.name == "to" and attribute.i == HALF:
                attribute.i = FULL


def used(node):
    """The names a node reads, with those that its subgraphs read from outside."""
    names = list(node.input)
    for attribute in node.attribute:
        if attribute.type == attribute.GRAPH:
            graph = attribute.g
            inside = {o for n in graph.node for o in n.output} | {t.name for t in graph.initializer}
            names += [i for n in graph.node for i in used(n) if i not in inside]
            names += [o.name for o in graph.output if o.name not in inside]
    return names


def sort(graph):
    makes = {o: i for i, n in enumerate(graph.node) for o in n.output}
    needs = [{makes[i] for i in used(n) if i in makes} for n in graph.node]
    needed_by = collections.defaultdict(list)
    for i, need in enumerate(needs):
        for j in need:
            needed_by[j].append(i)
    left = [len(n) for n in needs]
    ready = [i for i, n in enumerate(left) if n == 0]
    order = []
    while ready:
        i = heapq.heappop(ready)
        order.append(i)
        for k in needed_by[i]:
            left[k] -= 1
            if left[k] == 0:
                heapq.heappush(ready, k)
    assert len(order) == len(graph.node), "the graph has a cycle"
    nodes = [onnx.NodeProto.FromString(graph.node[i].SerializeToString()) for i in order]
    del graph.node[:]
    graph.node.extend(nodes)


def shapes(model):
    del model.graph.value_info[:]
    model = onnx.shape_inference.infer_shapes(model, data_prop=True)
    known = {}
    for value in [*model.graph.value_info, *model.graph.input]:
        kind = value.type.tensor_type
        if kind.HasField("shape") and all(d.HasField("dim_value") for d in kind.shape.dim):
            known[value.name] = [d.dim_value for d in kind.shape.dim]
    return model, known


def evaluate(node, values, opset):
    """A node's results, from its inputs' values."""
    inputs = [i for i in dict.fromkeys(node.input) if i]
    graph = onnx.helper.make_graph(
        [node], "one",
        [onnx.helper.make_tensor_value_info(i, onnx.helper.np_dtype_to_tensor_dtype(values[i].dtype), values[i].shape) for i in inputs],
        [onnx.ValueInfoProto(name=o) for o in node.output if o])
    one = onnx.helper.make_model(graph, opset_imports=opset, ir_version=10)
    session = onnxruntime.InferenceSession(one.SerializeToString(), providers=["CPUExecutionProvider"])
    return session.run(None, {i: values[i] for i in inputs})


def fold(model):
    """Works out what small constants there are; whether a branch was replaced by its nodes."""
    model, known = shapes(model)
    graph = model.graph
    values = {t.name: numpy_helper.to_array(t) for t in graph.initializer if np.prod(t.dims) <= SMALL}
    nodes, inlined, folded = [], 0, 0
    for node in graph.node:
        results = None
        if node.op_type == "Shape" and node.input[0] in known and not node.attribute:
            results = [np.array(known[node.input[0]], dtype=np.int64)]
        elif node.op_type == "If" and node.input[0] in values:
            wanted = "then_branch" if values[node.input[0]].item() else "else_branch"
            branch = next(a.g for a in node.attribute if a.name == wanted)
            prefix = f"{node.name or node.output[0]}/{wanted}/"
            inside = {o for n in branch.node for o in n.output} | {t.name for t in branch.initializer}
            names = {i: prefix + i for i in inside}
            names |= {o.name: result for o, result in zip(branch.output, node.output) if o.name in inside}
            for tensor in branch.initializer:
                tensor.name = names[tensor.name]
                graph.initializer.append(tensor)
            for inner in branch.node:
                assert not any(a.type == a.GRAPH for a in inner.attribute), "a branch in a branch"
                inner.input[:] = [names.get(i, i) for i in inner.input]
                inner.output[:] = [names.get(o, o) for o in inner.output]
                nodes.append(inner)
            for output, result in zip(branch.output, node.output):
                if output.name not in inside:
                    nodes.append(onnx.helper.make_node("Identity", [output.name], [result]))
            inlined += 1
            continue
        elif node.op_type not in RANDOM and node.op_type != "If" and all(i in values for i in node.input if i):
            results = evaluate(node, values, model.opset_import)
        if results is not None and all(r.size <= SMALL for r in results):
            for name, result in zip([o for o in node.output if o], results):
                values[name] = result
                graph.initializer.append(numpy_helper.from_array(np.array(result), name))
            folded += 1
        else:
            nodes.append(node)
    nodes = [onnx.NodeProto.FromString(n.SerializeToString()) for n in nodes]
    del graph.node[:]
    graph.node.extend(nodes)
    print(f"{folded} constants, {inlined} branches")
    return model, folded + inlined > 0


def clean(graph):
    """Removes what nothing uses."""
    while True:
        read = {i for n in graph.node for i in used(n)} | {o.name for o in graph.output}
        nodes = [n for n in graph.node if any(o in read for o in n.output)]
        if len(nodes) == len(graph.node):
            break
        nodes = [onnx.NodeProto.FromString(n.SerializeToString()) for n in nodes]
        del graph.node[:]
        graph.node.extend(nodes)
    for i in reversed([i for i, t in enumerate(graph.initializer) if t.name not in read]):
        del graph.initializer[i]


model = onnx.load(sys.argv[1])
convert(model.graph)
sort(model.graph)
for value in model.graph.input:
    for size in value.type.tensor_type.shape.dim:
        if size.dim_param:
            size.dim_value = 1
for value in model.graph.output:
    value.type.tensor_type.ClearField("shape")
again = True
while again:
    model, again = fold(model)
sort(model.graph)
clean(model.graph)
model, known = shapes(model)
print(f"{len(model.graph.node)} nodes, {sum(o not in known for n in model.graph.node for o in n.output)} shapes not known")
onnx.save(model, sys.argv[2])
