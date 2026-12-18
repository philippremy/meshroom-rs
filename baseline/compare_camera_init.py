#!/usr/bin/env python3
"""Compares the port's cameraInit with the baseline's, on the Monstree photos and on generated
images with chosen metadata.

Identifiers are computed differently by design, so views are matched by path, intrinsics by
content, and only which views share an intrinsic or a pose is compared.

Usage: python3 -I baseline/compare_camera_init.py    (after baseline/reference.sh and
`cargo build --release --bins`)
"""
import json
import re
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INSTALL = ROOT / "tmp/baseline/install"
UPSTREAM = INSTALL / "bin/aliceVision_cameraInit"
PORT = ROOT / "tmp/target/release/alicevision"
PHOTOS = ROOT / "tmp/datasets/monstree"
WORK = ROOT / "tmp/compare_camera_init"

# Metadata that only OpenImageIO derives, which the port does not have.
UNPORTED = ("ICCProfile", "jpeg:", "oiio:", "tiff:", "png:", "openexr:")
UNPORTED_KEYS = {"compression", "planarconfig", "screenWindowCenter", "screenWindowWidth"}

# ---------------------------------------------------------------- images

BYTE, ASCII, SHORT, LONG, RATIONAL, UNDEFINED = 1, 2, 3, 4, 5, 7
SRATIONAL = 10
MAKE, MODEL, ORIENTATION, XRES, YRES, UNIT = 0x10F, 0x110, 0x112, 0x11A, 0x11B, 0x128
DATETIME = 0x132
EXPOSURE, FNUMBER, ISO, ORIGINAL, APERTURE = 0x829A, 0x829D, 0x8827, 0x9003, 0x9202
BIAS, FOCAL, SUBSEC, PIXEL_X, PIXEL_Y, FOCAL35 = 0x9204, 0x920A, 0x9291, 0xA002, 0xA003, 0xA405
UNIQUE, BODY, SPECIFICATION, LENS_MODEL, LENS_SERIAL = 0xA420, 0xA431, 0xA432, 0xA434, 0xA435


def entry(order, tag, value):
    """(tag, type, count, bytes) from a text, an int, a (num, den) pair or a list of them."""
    if isinstance(value, str):
        data = value.encode() + b"\0"
        return tag, ASCII, len(data), data
    if isinstance(value, bytes):
        return tag, UNDEFINED, len(value), value
    values = value if isinstance(value, list) else [value]
    if tag in (0, 5):  # GPS version and altitude reference
        return tag, BYTE, len(values), bytes(values)
    if isinstance(values[0], tuple):
        signed = any(n < 0 for pair in values for n in pair)
        data = b"".join(struct.pack(order + ("ii" if signed else "II"), *p) for p in values)
        return tag, SRATIONAL if signed else RATIONAL, len(values), data
    kind, code = (LONG, "I") if tag in (PIXEL_X, PIXEL_Y) else (SHORT, "H")
    return tag, kind, len(values), struct.pack(order + code * len(values), *values)


def directory(order, entries, at):
    """A TIFF directory placed at offset `at`, with its long values after it."""
    entries = sorted(entries)
    head = struct.pack(order + "H", len(entries))
    data = b""
    data_at = at + 2 + 12 * len(entries) + 4
    for tag, kind, count, value in entries:
        head += struct.pack(order + "HHI", tag, kind, count)
        if len(value) <= 4:
            head += value.ljust(4, b"\0")
        else:
            head += struct.pack(order + "I", data_at + len(data))
            data += value + b"\0" * (len(value) % 2)
    return head + struct.pack(order + "I", 0) + data


def tiff_block(main, sub, gps, order="<", extra=b"", extra_entries=()):
    """An EXIF block, which is also a whole TIFF file when `extra` holds its pixels."""
    main_entries = [entry(order, t, v) for t, v in main.items()]
    main_entries += [(t, LONG, 1, struct.pack(order + "I", v)) for t, v in extra_entries]
    sub_entries = [entry(order, t, v) for t, v in sub.items()]
    gps_entries = [entry(order, t, v) for t, v in gps.items()]
    pointers = [(tag, entries) for tag, entries in ((0x8769, sub_entries), (0x8825, gps_entries))
                if entries]

    def build(offsets):
        first = main_entries + [(tag, LONG, 1, struct.pack(order + "I", offsets.get(tag, 0)))
                                for tag, _ in pointers]
        body = directory(order, first, 8 + len(extra))
        found = {}
        for tag, entries in pointers:
            found[tag] = 8 + len(extra) + len(body)
            body += directory(order, entries, found[tag])
        return body, found

    body, offsets = build({})
    body, _ = build(offsets)
    mark = b"II" if order == "<" else b"MM"
    return mark + struct.pack(order + "HI", 42, 8 + len(extra)) + extra + body


def blank_jpeg(width, height):
    """A JPEG without any metadata, made once per size from a photo."""
    cached = WORK / "blank" / f"{width}x{height}.jpg"
    if not cached.exists():
        cached.parent.mkdir(parents=True, exist_ok=True)
        source = next((PHOTOS / "mini3").glob("*.JPG"))
        subprocess.run(["sips", "-z", str(height), str(width), source, "--out", cached],
                       check=True, capture_output=True)
        data = cached.read_bytes()
        kept, at = data[:2], 2
        while data[at + 1] != 0xDA:
            length = struct.unpack(">H", data[at + 2:at + 4])[0]
            if not (0xE0 <= data[at + 1] <= 0xEF or data[at + 1] == 0xFE):
                kept += data[at:at + 2 + length]
            at += 2 + length
        cached.write_bytes(kept + data[at:])
    return cached.read_bytes()


def jpeg(path, main=None, sub=None, gps=None, size=(64, 48), jfif=None, order="<"):
    data = blank_jpeg(*size)
    segments = b""
    if jfif:
        unit, x, y = jfif
        segments += b"\xff\xe0" + struct.pack(">H5sHBHHBB", 16, b"JFIF", 0x101, unit, x, y, 0, 0)
    if main or sub or gps:
        block = b"Exif\0\0" + tiff_block(main or {}, sub or {}, gps or {}, order)
        segments += b"\xff\xe1" + struct.pack(">H", len(block) + 2) + block
    write(path, data[:2] + segments + data[2:])


def tiff(path, main=None, sub=None, size=(64, 48), order="<"):
    width, height = size
    pixels = bytes(width * height)
    base = {0x100: width, 0x101: height, 0x102: 8, 0x103: 1, 0x106: 1, 0x115: 1, 0x116: height}
    data = tiff_block({**base, **(main or {})}, sub or {}, {}, order, pixels,
                      extra_entries=((0x111, 8), (0x117, len(pixels))))
    write(path, data)


def png(path, main=None, sub=None, size=(64, 48), phys=None):
    width, height = size

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    out = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0))
    if phys:
        out += chunk(b"pHYs", struct.pack(">IIB", *phys))
    if main or sub:
        out += chunk(b"eXIf", tiff_block(main or {}, sub or {}, {}))
    out += chunk(b"IDAT", zlib.compress(bytes((width + 1) * height))) + chunk(b"IEND", b"")
    write(path, out)


def exr(path, attributes=(), size=(64, 48), aspect=1.0):
    width, height = size

    def attribute(name, kind, data):
        return name.encode() + b"\0" + kind.encode() + b"\0" + struct.pack("<i", len(data)) + data

    window = struct.pack("<iiii", 0, 0, width - 1, height - 1)
    head = b"\x76\x2f\x31\x01" + struct.pack("<i", 2)
    head += attribute("channels", "chlist", b"Y\0" + struct.pack("<iB3xii", 1, 0, 1, 1) + b"\0")
    head += attribute("compression", "compression", b"\0")
    head += attribute("dataWindow", "box2i", window) + attribute("displayWindow", "box2i", window)
    head += attribute("lineOrder", "lineOrder", b"\0")
    head += attribute("pixelAspectRatio", "float", struct.pack("<f", aspect))
    head += attribute("screenWindowCenter", "v2f", struct.pack("<ff", 0, 0))
    head += attribute("screenWindowWidth", "float", struct.pack("<f", 1))
    for name, value in attributes:
        if isinstance(value, str):
            head += attribute(name, "string", value.encode())
        elif isinstance(value, int):
            head += attribute(name, "int", struct.pack("<i", value))
        else:
            head += attribute(name, "float", struct.pack("<f", value))
    head += b"\0"
    line = bytes(2 * width)
    start = len(head) + 8 * height
    offsets = b"".join(struct.pack("<Q", start + y * (8 + len(line))) for y in range(height))
    lines = b"".join(struct.pack("<ii", y, len(line)) + line for y in range(height))
    write(path, head + offsets + lines)


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def camera(make="Apple", model="iPhone 7", focal=(399, 100), equivalent=None, when=None,
           **tags):
    """The keyword arguments of an image from an ordinary camera."""
    main = {MAKE: make, MODEL: model, DATETIME: when or "2020:01:02 03:04:05"}
    sub = {}
    if focal:
        sub[FOCAL] = focal
    if equivalent:
        sub[FOCAL35] = equivalent
    names = {"body": BODY, "lens_serial": LENS_SERIAL, "lens": LENS_MODEL, "unique": UNIQUE,
             "subsec": SUBSEC, "pixel_x": PIXEL_X, "pixel_y": PIXEL_Y}
    sub.update({names[key]: value for key, value in tags.items()})
    return {"main": main, "sub": sub}


# ---------------------------------------------------------------- running and comparing

def run(program, arguments, output):
    command = [program] + ([] if program == UPSTREAM else ["cameraInit"])
    result = subprocess.run(command + arguments + ["-o", output], capture_output=True, text=True,
                            env={"ALICEVISION_ROOT": str(INSTALL)})
    log = result.stdout + result.stderr
    return result.returncode, json.loads(output.read_text()) if output.exists() else None, log


def number(value):
    """Boost writes every digit of a number, the port as few as identify it."""
    if isinstance(value, dict):
        return {k: number(v) for k, v in value.items()}
    if isinstance(value, list):
        return [number(v) for v in value]
    try:
        return float(value)
    except (TypeError, ValueError):
        return value


def ported(metadata):
    return {k: v for k, v in (metadata or {}).items()
            if not k.startswith(UNPORTED) and k not in UNPORTED_KEYS}


def grouping(scene, key):
    groups = {}
    for view in scene["views"]:
        groups.setdefault(view.get(key), []).append(view["path"])
    return sorted(sorted(paths) for paths in groups.values())


def intrinsics_by_path(scene):
    cameras = {i["intrinsicId"]: {k: number(v) for k, v in i.items() if k != "intrinsicId"}
               for i in scene.get("intrinsics", [])}
    for camera in cameras.values():
        # The stand-in serial number of a rig camera holds the rig's identifier.
        camera["serialNumber"] = re.sub(r"_rig_\d+_", "_rig_N_", str(camera["serialNumber"]))
    return {v["path"]: cameras.get(v.get("intrinsicId")) for v in scene["views"]}


def differences(upstream, port):
    found = []
    a = {v["path"]: v for v in upstream["views"]}
    b = {v["path"]: v for v in port["views"]}
    if set(a) != set(b):
        return [f"views: {sorted(set(a) ^ set(b))}"]
    ca, cb = intrinsics_by_path(upstream), intrinsics_by_path(port)
    computed = ("viewId", "poseId", "intrinsicId", "imageGroupId", "rigId", "metadata")
    for path in sorted(a):
        name = path.rsplit("/", 1)[-1]
        x, y = a[path], b[path]
        for key in sorted(set(x) | set(y)):
            if key not in computed and x.get(key) != y.get(key):
                found.append(f"{name} {key}: {x.get(key)} / {y.get(key)}")
        ma, mb = ported(x.get("metadata")), ported(y.get("metadata"))
        for key in sorted(set(ma) | set(mb)):
            if ma.get(key) != mb.get(key):
                found.append(f"{name} metadata {key}: {ma.get(key)!r} / {mb.get(key)!r}")
        p, q = ca[path] or {}, cb[path] or {}
        for key in sorted(set(p) | set(q)):
            if p.get(key) != q.get(key):
                found.append(f"{name} intrinsic {key}: {p.get(key)} / {q.get(key)}")
    for key in ("intrinsicId", "poseId", "rigId"):
        if grouping(upstream, key) != grouping(port, key):
            found.append(f"views grouped by {key}: {grouping(upstream, key)} / "
                         f"{grouping(port, key)}")
    for key in sorted((set(upstream) | set(port)) - {"views", "intrinsics", "imageGroups"}):
        if key == "rigs":
            x, y = (sorted(len(r["subPoses"]) for r in s.get(key, [])) for s in (upstream, port))
        else:
            x, y = upstream.get(key), port.get(key)
        if x != y:
            found.append(f"{key}: {x} / {y}")
    kinds = [[g["imageGroupType"] for g in s.get("imageGroups", [])] for s in (upstream, port)]
    if kinds[0] != kinds[1]:
        found.append(f"image groups: {kinds[0]} / {kinds[1]}")
    return found


results = []


def report(name, found):
    results.append(not found)
    print(("ok    " if not found else "DIFFER ") + name)
    for line in found[:12]:
        print("        " + line[:200])
    if len(found) > 12:
        print(f"        ... {len(found) - 12} more")


def compare(name, arguments, expected=None):
    """Runs both on the same arguments. `expected` checks the port alone, where upstream is
    wrong: it gets upstream's and the port's scenes and returns what is amiss."""
    folder = WORK / "out" / name.replace(" ", "_").replace("/", "_")
    folder.mkdir(parents=True)
    code_a, a, log_a = run(UPSTREAM, arguments, folder / "upstream.sfm")
    code_b, b, log_b = run(PORT, arguments, folder / "port.sfm")
    (folder / "upstream.log").write_text(log_a)
    (folder / "port.log").write_text(log_b)
    if (code_a == 0) != (code_b == 0):
        report(name, [f"exit codes {code_a} / {code_b}: see {folder}"])
    elif code_a != 0:
        report(name + " (both fail)", [])
    elif expected:
        report(name + " (upstream differs)", expected(a, b))
    else:
        report(name, differences(a, b))


def case(name, images, options=(), expected=None):
    """A folder of generated images: (relative path, writer, keyword arguments)."""
    folder = WORK / "images" / name.replace(" ", "_")
    for path, writer, arguments in images:
        writer(folder / path, **arguments)
    compare(name, ["--imageFolder", str(folder), *options], expected)


# ---------------------------------------------------------------- cases

def pair(**arguments):
    """Two pictures from one camera, a second apart."""
    second = {**arguments, "main": {**arguments.get("main", {}), DATETIME: "2020:01:02 03:04:06"}}
    return [("a.jpg", jpeg, arguments), ("b.jpg", jpeg, second)]


def photo_cases():
    for name in ("mini3", "mini6", "full"):
        compare(f"monstree {name}", ["--imageFolder", str(PHOTOS / name)])
    photos = ["--imageFolder", str(PHOTOS / "mini6")]
    for options in (["--defaultFieldOfView", "45"], ["--defaultFieldOfView", "120"],
                    ["--defaultCameraModel", "pinhole", "--defaultDistortionModel", "brown"],
                    ["--defaultCameraModel", "equidistant"],
                    ["--defaultCameraModel", "equirectangular"],
                    ["--defaultFocalRatio", "2", "--defaultOffsetX", "3.5",
                     "--defaultOffsetY", "-2"],
                    ["--groupCameraFallback", "global"], ["--groupCameraFallback", "image"],
                    ["--viewIdMethod", "filename"], ["--isSequence", "True"],
                    ["--sensorDatabase", str(INSTALL / "share/aliceVision/cameraSensors.db")]):
        compare("monstree " + " ".join(o.rsplit("/", 1)[-1] for o in options), photos + options)


def sensor_cases():
    case("database exact", pair(**camera("Canon", "Canon EOS 5D Mark III", (50, 1))))
    case("database similar", pair(**camera("CANON INC.", "EOS 5D-Mark III", (50, 1))))
    case("unknown with equivalent", pair(**camera("Nobody", "Nothing 1", (4, 1), 28)))
    case("unknown without equivalent", pair(**camera("Nobody", "Nothing 1", (4, 1))),
         ["--defaultFieldOfView", "45"])
    case("equivalent only", pair(**camera("Nobody", "Nothing 1", None, 35)))
    case("known camera equivalent only", pair(**camera(focal=None, equivalent=28)))
    case("no make or model", pair(main={}, sub={FOCAL: (35, 1), FOCAL35: 52}))
    case("no metadata", pair(), ["--defaultFocalLength", "24"])
    case("no metadata and no default", pair())
    case("field of view", pair(), ["--defaultFieldOfView", "60"])
    case("unknown focal length", pair(**camera(focal=(65535, 1))),
         ["--defaultFocalLength", "4"])
    case("gopro", pair(**camera("GoPro", "HERO4 Black", (3, 1))))
    case("gopro one parameter", pair(**camera("GoPro", "HERO4 Black", (3, 1))),
         ["--defaultCameraModel", "pinhole", "--defaultDistortionModel", "fisheye1"])
    case("one image", [("a.jpg", jpeg, camera())])
    case("one image allowed", [("a.jpg", jpeg, camera())], ["--allowSingleView", "True"])
    case("serial numbers", [
        (f"{n}.jpg", jpeg, camera(body=body, lens_serial="L1", when=f"2020:01:02 03:04:0{n}"))
        for n, body in enumerate(["A", "A", "B"])])
    case("lens and unique id", pair(**camera(lens="Some 50mm", unique="0123")))


def format_cases():
    exif = camera(pixel_x=64, pixel_y=48)
    exif["main"].update({ORIENTATION: 6, XRES: (72, 1), YRES: (72, 1), UNIT: 2})
    exif["sub"].update({EXPOSURE: (1, 3), FNUMBER: (28, 10), ISO: 100, BIAS: (-2, 3),
                        APERTURE: (2159, 1273), ORIGINAL: "2019:12:31 23:59:59", SUBSEC: "5",
                        SPECIFICATION: [(399, 100), (399, 100), (9, 5), (9, 5)],
                        0x9000: b"0231", 0xA000: b"0100", 0x9101: b"\1\2\3\0"})
    gps = {0: [2, 3, 0, 0], 1: "N", 2: [(37, 1), (43, 1), (2381, 100)], 5: 0,
           6: (96750, 79)}
    case("jpeg tags", [("a.jpg", jpeg, {**exif, "gps": gps}),
                       ("b.jpg", jpeg, {**exif, "gps": gps, "order": ">"})])
    # One camera per case: upstream gives cameras that differ only in pixel aspect ratio the
    # same key (see bug_cases).
    for jfif in [(0, 1, 1), (1, 72, 72), (1, 300, 150), (0, 4, 3), (2, 10, 20)]:
        case("jfif density " + " ".join(map(str, jfif)), pair(**camera(), jfif=jfif))
    resolution = {XRES: (300, 1), YRES: (150, 1)}
    squeezed = camera()
    squeezed["main"].update(resolution)
    case("jpeg exif densities", pair(**squeezed))
    plain = camera()
    case("tiff", [("a.tif", tiff, plain), ("b.tiff", tiff, {**camera(), "order": ">"})])
    unit = camera()
    unit["main"].update({**resolution, UNIT: 2})
    square = camera()
    square["main"].update({XRES: (72, 1), YRES: (72, 1), UNIT: 3})
    for name, arguments in (("unequal", unit), ("square", square)):
        case("tiff resolution " + name, [("a.tif", tiff, arguments), ("b.tif", tiff, arguments)],
             ["--defaultFocalRatio", "2"])
    for phys in (None, (2835, 2835, 1), (1, 2, 0), (2835, 5670, 1)):
        arguments = {**camera(), "phys": phys}
        case(f"png {phys}", [("a.png", png, arguments), ("b.png", png, arguments)])
    case("png plain", [("a.png", png, {}), ("b.png", png, {"size": (48, 64)})],
         ["--defaultFieldOfView", "50"])
    attributes = [("Make", "Apple"), ("Model", "iPhone 7"), ("Exif:FocalLength", 3.99),
                  ("AliceVision:SensorWidth", "4.890000"), ("owner", "someone"),
                  ("capDate", "2020:01:02 03:04:05"), ("expTime", 0.5), ("aperture", 2.8),
                  ("Exif:PixelXDimension", 64)]
    case("exr", [("a.exr", exr, {"attributes": attributes}),
                 ("b.exr", exr, {"attributes": attributes, "aspect": 1.5, "size": (80, 40)})])
    case("exr plain", [("a.exr", exr, {}), ("b.exr", exr, {})], ["--defaultFieldOfView", "50"])


def layout_cases():
    shots = []
    for camera_number in range(2):
        for frame in range(1, 3):
            shots.append((f"rig/{camera_number}/frame_{frame}.jpg", jpeg,
                          camera(when=f"2020:01:02 03:0{camera_number}:0{frame}")))
    case("rig", shots)
    case("rig with a wrong camera number",
         [(f"rig/5/{n}.jpg", jpeg, camera(when=f"2020:01:02 03:04:0{n}")) for n in (1, 2)])
    series = [("ps_1", name, second) for second, name in enumerate(["c", "a", "b"])]
    series += [("hdr_2", "x", 7), ("hdr_2", "ambient", 8), ("plain", "y", 9)]
    case("pose groups", [(f"{folder}/{name}.jpg", jpeg,
                          camera(when=f"2020:01:02 03:04:0{second}"))
                         for folder, name, second in series])
    case("folders", [(f"{folder}/{n}.jpg", jpeg, camera(when=f"2020:01:02 03:04:0{n}"))
                     for folder, n in (("one", 1), ("one", 2), ("two/deeper", 3))])
    case("number in file name", [(f"IMG_{n}-v2.final.jpg", jpeg,
                                  camera(when=f"2020:01:02 03:04:0{n}")) for n in (1, 2)])


def bug_cases():
    """Upstream keys intrinsics by 32 bits of a hash that are the same for focal lengths like
    these, and so gives them one camera."""
    focals = [24, 35, 50, 70]

    def separate(upstream, port):
        cameras = intrinsics_by_path(port)
        found = sorted(c["focalLength"] for c in cameras.values())
        merged = len(upstream["intrinsics"])
        print(f"        upstream: {merged} intrinsic(s); port: {len(port['intrinsics'])}")
        return [] if found == focals and len(port["intrinsics"]) == 4 else [f"{found}"]

    case("focal lengths that collide",
         [(f"{f}.jpg", jpeg, camera("Canon", "Canon EOS 5D Mark III", (f, 1),
                                    when=f"2020:01:02 03:04:{f % 60:02}")) for f in focals],
         expected=separate)


def input_cases():
    """Completing a scene, the way Meshroom calls the program."""
    folder = WORK / "input"
    paths = []
    for n in range(3):
        path = folder / f"images/{n}.jpg"
        jpeg(path, **camera(when=f"2020:01:02 03:04:0{n}"))
        paths.append(str(path))

    def scene(name, views, intrinsics=()):
        file = folder / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(json.dumps({"version": [1, 2, 13], "views": views,
                                    "intrinsics": list(intrinsics), "featureFolder": "",
                                    "matchingFolder": ""}, indent=4))
        return ["--input", str(file)]

    compare("input paths only", scene("paths.sfm", [{"path": p} for p in paths]))

    intrinsic = {
        "intrinsicId": 777, "initialFocalLength": -1.0, "focalLength": 5.5, "pixelRatio": 1.0,
        "pixelRatioLocked": True, "scaleLocked": False, "offsetLocked": False,
        "distortionLocked": False, "type": "pinhole", "distortionType": "radialk3",
        "width": 64, "height": 48, "sensorWidth": 6.0, "sensorHeight": 4.5,
        "serialNumber": "mine", "principalPoint": [1.0, 2.0], "initializationMode": "calibrated",
        "distortionInitializationMode": "none", "distortionParams": [0.1, 0.0, 0.0],
        "undistortionOffset": [0.0, 0.0], "undistortionParams": [], "undistortionType": "none",
        "locked": True,
    }
    metadata = {"Make": "Apple", "Model": "iPhone 7", "Exif:FocalLength": "3.99"}
    complete = [{"viewId": 100 + n, "poseId": 100 + n, "path": p, "intrinsicId": 777,
                 "metadata": metadata} for n, p in enumerate(paths[:2])]
    new = [{"path": paths[2]}]

    compare("input with a camera", scene("camera.sfm", complete + new, [intrinsic]))
    without_focal = {**intrinsic, "focalLength": -1.0}
    compare("input with a camera lacking a focal length",
            scene("nofocal.sfm", complete, [without_focal]))
    # Meshroom's viewpoints without metadata: it is read from the images.
    compare("input without metadata",
            scene("bare.sfm", [{"viewId": 100 + n, "poseId": 100 + n, "path": p,
                                "intrinsicId": -1 & 0xFFFFFFFF, "metadata": {}}
                               for n, p in enumerate(paths)]))


def main():
    shutil.rmtree(WORK, ignore_errors=True)
    photo_cases()
    sensor_cases()
    format_cases()
    layout_cases()
    bug_cases()
    input_cases()
    print(f"{sum(results)} of {len(results)} cases agree")
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
