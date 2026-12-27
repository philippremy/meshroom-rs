# Shared settings for the baseline build. Source from bash.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Generated files. A git worktree shares those of the main checkout: the
# upstream sources and the baseline build are too large to have twice.
TMP="$ROOT/tmp"
if [ ! -d "$TMP/upstream" ]; then
    MAIN="$(git -C "$ROOT" worktree list --porcelain 2>/dev/null | sed -n '1s/^worktree //p')"
    [ -n "$MAIN" ] && [ -d "$MAIN/tmp/upstream" ] && TMP="$MAIN/tmp"
fi

UPSTREAM_URL=https://github.com/alicevision/AliceVision.git
UPSTREAM_COMMIT=fd2149bbaadeb8d738c86e239ae63bd4e0b62034

SRC="$TMP/upstream/AliceVision"
TOOLS="$TMP/tools"
BASE="$TMP/baseline"
BUILD="$BASE/build"
INSTALL="$BASE/install"
LOGS="$BASE/logs"

export UV_CACHE_DIR="$TOOLS/uv-cache"
export UV_PYTHON_INSTALL_DIR="$TOOLS/python"
export UV_PYTHON_PREFERENCE=only-managed
