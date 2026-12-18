# Shared settings for the baseline build. Source from bash.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

UPSTREAM_URL=https://github.com/alicevision/AliceVision.git
UPSTREAM_COMMIT=fd2149bbaadeb8d738c86e239ae63bd4e0b62034

SRC="$ROOT/tmp/upstream/AliceVision"
TOOLS="$ROOT/tmp/tools"
BASE="$ROOT/tmp/baseline"
BUILD="$BASE/build"
INSTALL="$BASE/install"
LOGS="$BASE/logs"

export UV_CACHE_DIR="$TOOLS/uv-cache"
export UV_PYTHON_INSTALL_DIR="$TOOLS/python"
export UV_PYTHON_PREFERENCE=only-managed
