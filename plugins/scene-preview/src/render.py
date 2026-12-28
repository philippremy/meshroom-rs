"""Renders the lines of a mesh, white on black, from every camera it is given.

Run by Blender for `scenePreview`, which says how in `blender.rs`:

    blender -b --factory-startup --python render.py -- job.json

It prints "RENDERED <n>" after each camera, and ends when its standard input does, so that it
does not go on without the program that started it.
"""

import json
import os
import sys
import threading

import bpy
import numpy
from mathutils import Matrix


def end_with_parent():
    while os.read(0, 4096):
        pass
    os._exit(1)


def load_mesh(path, vertex_count):
    """Three floats for each vertex, then three indices for each triangle."""
    data = numpy.fromfile(path, dtype="<u4")
    vertices = data[: 3 * vertex_count].view("<f4")
    corners = data[3 * vertex_count :].astype(numpy.int32)
    triangles = len(corners) // 3
    mesh = bpy.data.meshes.new("Scene")
    mesh.vertices.add(vertex_count)
    mesh.vertices.foreach_set("co", vertices)
    mesh.loops.add(len(corners))
    mesh.loops.foreach_set("vertex_index", corners)
    mesh.polygons.add(triangles)
    mesh.polygons.foreach_set("loop_start", numpy.arange(triangles, dtype=numpy.int32) * 3)
    mesh.update(calc_edges=True)
    mesh.validate()
    return mesh


def material(edges):
    """Black, so that it hides what is behind it, with white edges if wanted."""
    result = bpy.data.materials.new("Surface")
    result.use_nodes = True
    nodes, links = result.node_tree.nodes, result.node_tree.links
    nodes.clear()
    emission = nodes.new("ShaderNodeEmission")
    emission.inputs["Color"].default_value = (0, 0, 0, 1)
    if edges:
        wireframe = nodes.new("ShaderNodeWireframe")
        wireframe.use_pixel_size = True
        wireframe.inputs["Size"].default_value = 2.0
        links.new(wireframe.outputs["Fac"], emission.inputs["Color"])
    output = nodes.new("ShaderNodeOutputMaterial")
    links.new(emission.outputs["Emission"], output.inputs["Surface"])
    return result


def draw_outlines(scene):
    """Silhouettes and creases, by Freestyle."""
    scene.render.use_freestyle = True
    settings = scene.view_layers[0].freestyle_settings
    lines = settings.linesets[0] if settings.linesets else settings.linesets.new("Lines")
    if lines.linestyle is None:
        lines.linestyle = bpy.data.linestyles.new("Lines")
    lines.linestyle.color = (1, 1, 1)
    lines.linestyle.thickness = 2.0


def main():
    threading.Thread(target=end_with_parent, daemon=True).start()
    with open(sys.argv[sys.argv.index("--") + 1], encoding="utf-8") as file:
        job = json.load(file)

    scene = bpy.context.scene
    for thing in list(bpy.data.objects):
        bpy.data.objects.remove(thing)
    scene.world = None
    # The one engine that needs neither a screen nor a GPU.
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 8
    scene.cycles.use_adaptive_sampling = False
    scene.cycles.use_denoising = False
    scene.cycles.max_bounces = 0
    scene.render.use_persistent_data = True
    scene.render.resolution_percentage = 100
    scene.view_settings.view_transform = "Raw"
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"
    scene.render.image_settings.compression = 0

    mesh = load_mesh(job["mesh"], job["vertices"])
    outlines = job["shading"] == "line_art"
    mesh.materials.append(material(edges=not outlines))
    scene.collection.objects.link(bpy.data.objects.new("Scene", mesh))
    if outlines:
        draw_outlines(scene)

    lens = bpy.data.cameras.new("Camera")
    lens.sensor_fit = "HORIZONTAL"
    camera = bpy.data.objects.new("Camera", lens)
    scene.collection.objects.link(camera)
    scene.camera = camera
    for number, view in enumerate(job["cameras"]):
        scene.render.resolution_x = view["width"]
        scene.render.resolution_y = view["height"]
        lens.lens = view["focal"] * lens.sensor_width / view["width"]
        lens.shift_x, lens.shift_y = view["shift"]
        lens.clip_start, lens.clip_end = view["clip"]
        camera.matrix_world = Matrix(view["matrix"])
        scene.render.filepath = view["output"]
        bpy.ops.render.render(write_still=True)
        print("RENDERED", number, flush=True)


main()
