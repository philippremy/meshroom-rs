#!/bin/bash
# Fetches the pinned AliceVision sources and the build tools macOS does not ship.
# Everything lands in ./tmp; nothing is installed system-wide.
set -euo pipefail
source "$(dirname "$0")/env.sh"

if [ ! -d "$SRC/.git" ]; then
    git clone "$UPSTREAM_URL" "$SRC"
fi
git -C "$SRC" checkout --quiet --detach "$UPSTREAM_COMMIT"
for patch in "$ROOT"/baseline/patches/*.patch; do
    # Skip patches that are already applied.
    git -C "$SRC" apply --reverse --check "$patch" 2>/dev/null || git -C "$SRC" apply "$patch"
done

# Python 3.12 (as INSTALL_macOS.md recommends) and pkg-config (FFmpeg needs it to find libvpx).
if [ ! -x "$TOOLS/venv/bin/python" ]; then
    uv python install --no-bin 3.12
    uv venv --python 3.12 "$TOOLS/venv"
fi
uv pip install --python "$TOOLS/venv/bin/python" pkgconf==2.* numpy

mkdir -p "$TOOLS/bin"
PKGCONF="$(find "$TOOLS/venv/lib" -type f -name pkgconf -perm -u+x | head -1)"
[ -n "$PKGCONF" ] || { echo "pkgconf binary not found" >&2; exit 1; }
ln -sf "$PKGCONF" "$TOOLS/bin/pkg-config"

# CMake must be >= 3.30 and < 4.0.
CMAKE="$(realpath "$(command -v cmake)")"
"$CMAKE" --version | head -1 | grep -Eq ' 3\.(3[0-9]|[4-9][0-9])\.' || { echo "need CMake 3.30-3.x" >&2; exit 1; }
ln -sf "$CMAKE" "$TOOLS/bin/cmake"
ln -sf "$(dirname "$CMAKE")/ctest" "$TOOLS/bin/ctest"
