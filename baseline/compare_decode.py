#!/usr/bin/env python3
"""Compares the gray values the port reads from images with the ones upstream hands to feature
extraction, bit for bit, on Monstree photos and on generated images.

It takes three photos, or all of them with --full: use that after upgrading a decoder.

Usage: python3 -I baseline/compare_decode.py [--full]    (after baseline/reference.sh and
`cargo build --release --examples`; uses macOS's sips and Xcode's clang++)
"""
import os
import random
import shlex
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INSTALL = ROOT / "tmp/baseline/install"
BUILD = ROOT / "tmp/baseline/build"
PORT = ROOT / "target/release/examples/gray"
PHOTOS = ROOT / "tmp/datasets/monstree"
WORK = ROOT / "tmp/compare_decode"
CMYK_PROFILE = "/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc"

# Cases where the port is known to differ, as listed in docs/agents/gaps.md.
KNOWN = {
    "arithmetic.jpg": "port refuses",
    "palette.tif": "port refuses",
    "cmyk.tif": "within 1/255",
    "truncated.jpg": "differs",
    "half_dwaa.exr": "within 1/255",
    "half_dwab.exr": "within 1/255",
    "tagged_linear.png": "differs",
}

# ---------------------------------------------------------------- building the upstream side


def flags():
    """The definitions, include paths and options upstream's image library was built with."""
    path = next(BUILD.glob("**/aliceVision_image.dir/flags.make"))
    values = dict(line.split(" = ", 1) for line in path.read_text().splitlines() if " = " in line)
    return [a for key in ("CXX_FLAGS", "CXX_DEFINES", "CXX_INCLUDES") for a in shlex.split(values[key])]


def compile_tool(name, extra):
    link = [f"-L{INSTALL}/lib", "-lOpenImageIO", "-lOpenImageIO_Util", f"-Wl,-rpath,{INSTALL}/lib"]
    subprocess.run(
        ["xcrun", "clang++", str(ROOT / f"baseline/decode/{name}.cpp"), "-o", str(WORK / name), *extra, *link],
        check=True,
    )


# ---------------------------------------------------------------- images written by hand


def png(path, width, height, depth, color, row, extra=b"", interlace=0):
    """A PNG whose pixel (x, y) holds the samples row(x, y)."""

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    def pack(values):
        if depth == 8:
            return bytes(values)
        if depth == 16:
            return struct.pack(f">{len(values)}H", *values)
        packed, byte, bits = bytearray(), 0, 0
        for value in values:
            byte, bits = (byte << depth) | value, bits + depth
            if bits == 8:
                packed.append(byte)
                byte, bits = 0, 0
        if bits:
            packed.append(byte << (8 - bits))
        return bytes(packed)

    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[color]
    adam7 = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
    raw = bytearray()
    for x0, y0, dx, dy in adam7 if interlace else [(0, 0, 1, 1)]:
        for y in range(y0, height, dy):
            values = [v for x in range(x0, width, dx) for v in row(x, y)[:channels]]
            if values:
                raw += b"\0" + pack(values)
    head = struct.pack(">IIBBBBB", width, height, depth, color, 0, 0, interlace)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", head)
        + extra
        + chunk(b"IDAT", zlib.compress(bytes(raw)))
        + chunk(b"IEND", b"")
    )
    return chunk


def tiff(path, width, height, photometric, bits, channels, strip, extra=()):
    """An uncompressed little endian TIFF with one strip."""
    tags = sorted(
        [(256, 3, [width]), (257, 3, [height]), (258, 3, [bits] * channels), (259, 3, [1])]
        + [(262, 3, [photometric]), (273, 4, [0]), (277, 3, [channels]), (278, 3, [height])]
        + [(279, 4, [len(strip)]), *extra]
    )
    entries = [(t, k, len(v), struct.pack(f"<{len(v)}{'H' if k == 3 else 'I'}", *v)) for t, k, v in tags]
    ifd_end = 8 + 2 + 12 * len(entries) + 4
    strip_at = ifd_end + sum(len(data) for *_, data in entries if len(data) > 4)
    directory, long_values = bytearray(struct.pack("<H", len(entries))), bytearray()
    for tag, kind, count, data in entries:
        if tag == 273:
            data = struct.pack("<I", strip_at)
        if len(data) > 4:
            directory += struct.pack("<HHII", tag, kind, count, ifd_end + len(long_values))
            long_values += data
        else:
            directory += struct.pack("<HHI", tag, kind, count) + data.ljust(4, b"\0")
    path.write_bytes(b"II*\0" + struct.pack("<I", 8) + directory + b"\0\0\0\0" + long_values + strip)


def handmade(out):
    """Encodings OpenImageIO does not write."""
    w, h = 37, 29
    chunk = png(out / "gray8_small.png", w, h, 8, 0, lambda x, y: [(x * 7 + y) % 256])

    def rgb(x, y):
        return [(x * 7) % 256, (y * 9) % 256, (x + y) * 3 % 256]

    def index(x, y):
        return [(x + y) % 16]

    palette = chunk(b"PLTE", bytes(v for i in range(16) for v in (i * 17, 255 - i * 17, i * 5)))
    png(out / "palette8.png", w, h, 8, 3, index, palette)
    png(out / "palette4.png", w, h, 4, 3, index, palette)
    png(out / "palette_trns.png", w, h, 8, 3, index, palette + chunk(b"tRNS", bytes(range(0, 256, 17))))
    png(out / "gray1.png", w, h, 1, 0, lambda x, y: [(x ^ y) & 1])
    png(out / "gray2.png", w, h, 2, 0, lambda x, y: [(x + y) % 4])
    png(out / "gray4.png", w, h, 4, 0, lambda x, y: [(x + y) % 16])
    png(out / "gray_alpha.png", w, h, 8, 4, lambda x, y: [x * 6 % 256, 200])
    png(out / "interlaced.png", w, h, 8, 2, rgb, interlace=1)
    png(out / "trns_rgb.png", w, h, 8, 2, rgb, chunk(b"tRNS", struct.pack(">HHH", *rgb(3, 3))))
    png(out / "gamma_linear.png", w, h, 8, 2, rgb, chunk(b"gAMA", struct.pack(">I", 100000)))
    png(out / "gamma_45455.png", w, h, 8, 2, rgb, chunk(b"gAMA", struct.pack(">I", 45455)))
    png(out / "srgb_chunk.png", w, h, 8, 2, rgb, chunk(b"sRGB", b"\0"))
    # Every pair of an 8 bit color and alpha, and random 16 bit ones, to check the rounding.
    png(out / "alpha_pairs8.png", 256, 256, 8, 6, lambda x, y: [x, x, 255 - x, y])
    random.seed(1)
    values = [random.randrange(65536) for _ in range(512 * 512 * 4)]
    png(out / "alpha_random16.png", 512, 512, 16, 6, lambda x, y: values[(y * 512 + x) * 4 :][:4])

    colormap = [i * 257 % 65536 for i in range(256)] + [(255 - i) * 257 for i in range(256)]
    colormap += [i * 100 for i in range(256)]
    ramp = bytes((x + y) % 256 for y in range(h) for x in range(w))
    tiff(out / "palette.tif", w, h, 3, 8, 1, ramp, [(320, 3, colormap)])
    tiff(out / "bilevel.tif", w, h, 1, 1, 1, bytes([0xAA]) * ((w + 7) // 8 * h))
    tiff(out / "white_is_zero.tif", w, h, 0, 8, 1, ramp)
    four = bytes(v for y in range(h) for x in range(w) for v in [*rgb(x, y), 40])
    tiff(out / "cmyk.tif", w, h, 5, 8, 4, four)
    pairs = bytes(v for y in range(256) for x in range(256) for v in (x, x, 255 - x, y))
    tiff(out / "unassociated.tif", 256, 256, 2, 8, 4, pairs, [(338, 3, [2])])


def jpegs(source_rgb, width, height, out):
    """JPEG options that cameras and other encoders use, written by libjpeg-turbo's cjpeg."""
    cjpeg = BUILD / "external/turbojpeg_build/cjpeg"
    if not cjpeg.exists():
        print(f"skipped the cjpeg variants: {cjpeg} is not there")
        return
    ppm = WORK / "source.ppm"
    ppm.write_bytes(f"P6\n{width} {height}\n255\n".encode() + source_rgb)
    for name, options in {
        "restart_rows": ["-restart", "1"],
        "restart_blocks": ["-restart", "3B"],
        "restart_progressive": ["-restart", "1", "-progressive"],
        "arithmetic": ["-arithmetic"],
        "sub_440": ["-sample", "1x2"],
        "odd_sampling": ["-sample", "2x2,2x1,1x2"],
        "rgb_coded": ["-rgb"],
        "bits12": ["-precision", "12"],
    }.items():
        subprocess.run([cjpeg, "-quality", "85", *options, "-outfile", out / f"{name}.jpg", ppm], check=True)


def generate():
    out = WORK / "images"
    out.mkdir()
    photo = PHOTOS / "mini3/IMG_1024.JPG"
    subprocess.run([WORK / "make", photo, out], check=True, env=environment())
    handmade(out)
    quiet = {"check": True, "stdout": subprocess.DEVNULL}
    subprocess.run(["sips", "-m", CMYK_PROFILE, out / "sub_4-4-4.jpg", "--out", out / "cmyk.jpg"], **quiet)
    whole = (out / "sub_4-2-0.jpg").read_bytes()
    (out / "truncated.jpg").write_bytes(whole[: len(whole) // 2])
    # A crop of the photo as plain samples, for cjpeg.
    bmp = WORK / "source.bmp"
    subprocess.run(["sips", "-s", "format", "bmp", out / "rgb8.png", "--out", bmp], **quiet)
    jpegs(*bitmap(bmp.read_bytes()), out)
    return sorted(out.iterdir())


def bitmap(data):
    """RGB samples, width and height of a 24 or 32 bit BMP."""
    offset, width, height, depth = (
        struct.unpack_from("<I", data, 10)[0],
        struct.unpack_from("<i", data, 18)[0],
        struct.unpack_from("<i", data, 22)[0],
        struct.unpack_from("<H", data, 28)[0],
    )
    step = depth // 8
    stride = (width * step + 3) // 4 * 4
    rows = range(abs(height) - 1, -1, -1) if height > 0 else range(abs(height))
    rgb = bytearray()
    for y in rows:
        row = data[offset + y * stride :][: width * step]
        for x in range(width):
            rgb += row[x * step : x * step + 3][::-1]
    return bytes(rgb), width, abs(height)


# ---------------------------------------------------------------- comparison


def environment():
    return {**os.environ, "ALICEVISION_ROOT": str(INSTALL)}


def read(program, image):
    """The size line and the gray values, or None where the program refuses the image."""
    output = WORK / f"{program.name}.f32"
    output.unlink(missing_ok=True)
    run = subprocess.run([program, image, output], capture_output=True, env=environment())
    if run.returncode != 0:
        return None
    return run.stdout.split(b"\n")[-2], output.read_bytes()


def compare(image):
    upstream, port = read(WORK / "dump", image), read(PORT, image)
    if upstream is None:
        return "both refuse" if port is None else "only upstream refuses"
    if port is None:
        return "port refuses"
    if upstream == port:
        return "same"
    if upstream[0] != port[0] or len(upstream[1]) != len(port[1]):
        return "size differs"
    pairs = zip(memoryview(upstream[1]).cast("f"), memoryview(port[1]).cast("f"))
    return "within 1/255" if max(abs(a - b) for a, b in pairs) <= 1 / 255 + 1e-6 else "differs"


def main():
    if not PORT.exists():
        sys.exit(f"{PORT} is missing: cargo build --release --examples")
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    include = [f"-I{INSTALL}/include", f"-I{INSTALL}/include/Imath", "-std=c++20", "-O2"]
    compile_tool("make", include)
    compile_tool("dump", [*flags(), f"-F{INSTALL}/lib", "-framework", "aliceVision_image"])

    photos = sorted((PHOTOS / ("full" if "--full" in sys.argv[1:] else "mini3")).glob("*.JPG"))
    cases = photos + generate()
    unexpected = 0
    for image in cases:
        result = compare(image)
        expected = KNOWN.get(image.name, "same")
        if result == "both refuse" and image.name in ("gray_alpha.png", "bits12.jpg"):
            expected = result
        if result != expected:
            unexpected += 1
            print(f"{image.name}: {result}, expected {expected}")
    print(f"{len(cases) - unexpected} of {len(cases)} as expected ({len(photos)} Monstree photos)")
    sys.exit(1 if unexpected else 0)


if __name__ == "__main__":
    main()
