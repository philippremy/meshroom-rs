"""Starts Meshroom with its settings in tmp/meshroom, and can drive it and save its window.

Run through `baseline/meshroom.sh run [args...]`, or `shots <what>`, where <what> is
  home                      the home page
  project <images> <node>   a photogrammetry project on <images>, computed up to <node>
The window is grabbed from inside Qt, so no screen recording permission is needed.
"""

import os
import resource
import shutil
import sys
import time

START = time.monotonic()

from PySide6.QtCore import QSettings, QTimer

import meshroom
from meshroom.common import Backend

meshroom.setupEnvironment(backend=Backend.PYSIDE)

import meshroom.ui
import meshroom.ui.app

mr, what, *rest = sys.argv[1:]
shots = os.path.join(mr, "shots")
os.makedirs(shots, exist_ok=True)

# Keep settings out of ~/Library/Preferences.
QSettings.setDefaultFormat(QSettings.IniFormat)
QSettings.setPath(QSettings.IniFormat, QSettings.UserScope, os.path.join(mr, "settings"))

argv = [sys.argv[0]]
if what == "run":
    argv += rest
elif what == "project":
    images, target = rest
    project = os.path.join(mr, "projects", "shots")
    shutil.rmtree(project, ignore_errors=True)
    os.makedirs(project)
    argv += ["--pipeline", "photogrammetry", "--importRecursive", images,
             "--save", os.path.join(project, "shots.mg")]

app = meshroom.ui.app.MeshroomApp(argv)
meshroom.ui.uiInstance = app
app.aboutToQuit.connect(app.terminateManual)
if what == "run":
    sys.exit(app.exec())
window = app.engine.rootObjects()[0]
window.setWidth(1680)
window.setHeight(1050)


def items(item):
    yield item
    for child in item.childItems():
        yield from items(child)


def find(className):
    return [i for i in items(window.contentItem()) if i.metaObject().className().startswith(className)]


def grab(name):
    path = os.path.join(shots, name + ".png")
    window.grabWindow().save(path)
    print("saved", path, flush=True)


def node(name):
    return next(n for n in app.activeProject.graph.nodes if n.nodeType == name)


def steps():
    """Each yield is a pause in milliseconds, during which the interface runs."""
    print(f"started in {time.monotonic() - START:.1f} s", flush=True)
    yield 4000
    if what == "home":
        grab("home")
        return

    grab("project")

    scene = app.activeProject
    scene.execute(node(target))
    began = time.monotonic()
    yield 6000
    grab("computing")
    while scene.computingLocally and time.monotonic() - began < 900:
        yield 1000
    print(f"computed in {time.monotonic() - began:.0f} s: "
          f"{[(n.name, n.getGlobalStatus().name) for n in scene.graph.nodes]}", flush=True)

    selected = node(target)
    scene.selectNodes([selected])
    scene.selectedNode = selected
    viewpoints = node("CameraInit").attribute("viewpoints").value
    scene.setSelectedViewId(str(viewpoints.at(0).viewId.value))
    # The graph at its natural size, from the first node on: it opens zoomed to fit.
    editors = find("GraphEditor_QMLTYPE")
    for item in items(editors[0]) if editors else []:
        if item.scale() < 0.99 and item.childItems():
            item.setScale(1.0)
            item.setX(40)
            item.setY(editors[0].height() / 3)
            break
    yield 3000
    grab("project-selected")
    bars = [b for b in find("TabBar") if b.property("count") >= 5]
    for index, name in enumerate(["attributes", "log", "statistics", "status", "files", "documentation", "notes"]):
        if not bars:
            print("no node editor tabs found", flush=True)
            break
        bars[0].setProperty("currentIndex", index)
        yield 2500
        grab("node-" + name)


generator = steps()


def advance():
    try:
        pause = next(generator)
    except StopIteration:
        usage = resource.getrusage(resource.RUSAGE_SELF)
        print(f"peak memory {usage.ru_maxrss / 2**20:.0f} MiB, "
              f"CPU time {usage.ru_utime + usage.ru_stime:.1f} s", flush=True)
        window.hide()
        os._exit(0)
    except Exception:
        import traceback
        traceback.print_exc()
        os._exit(1)
    QTimer.singleShot(pause, advance)


QTimer.singleShot(0, advance)
app.exec()
