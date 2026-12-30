# What is missing

The full photogrammetry pipeline works, as do camera tracking, panoramas, HDR, laser scans, color charts and objects taken from two sides. The [complete list of gaps](agents/gaps.md) says for each why and where in the code. The most important:

## Programs

- **59 of upstream's 120 programs** are ported, those Meshroom's templates use first (`plugins/alicevision/programs.list`). Photometric stereo is not going to be.
- **Features:** SIFT and DSP-SIFT only. No AKAZE, CCTag or AprilTag markers.
- **Camera rigs** are refused in the reconstruction. Rigs are read and written.
- **Lens correction profiles** (`.lcp`) and DNG color profiles are not read.
- **Texturing** makes color textures only, no normal, height or displacement maps.
- **Python** bindings (`pyalicevision`) and nodes written in Python do not work.

## Meshroom

- **Computing** runs on this computer only: nothing is submitted to a render farm.
- **Plugins** of upstream do not load, as they are Python. Ours have [another format](plugins.md).
- **Graph editor:** no backdrops. A project cannot be edited while it computes.
- **2D viewer:** no HDR, panorama or lens distortion view, and images cannot be compared.
- **3D viewer:** no Alembic files and no depth maps.
- **Shapes and animated values** are shown, but not edited.

## Systems

- **Development and most testing** is on a Mac with Apple silicon. Linux packages were tried in containers, Windows mostly only type-checked.
- **GPU:** Metal on macOS, Vulkan elsewhere. CUDA and ROCm can be built in, but have not been tried.
- **x86-64** needs AVX2 on Windows and Linux.
