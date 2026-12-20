#!/bin/bash
# Builds AdaptiveCpp with its experimental Metal backend into tmp/metal/acpp.
# Needs `brew install llvm@22 lld@22` (22 is the newest LLVM it accepts), Xcode, and the finished
# baseline, whose OpenMP runtime it uses: a program must not load two.
set -euo pipefail
source "$(dirname "$0")/env.sh"

LLVM=/opt/homebrew/opt/llvm@22
LLD=/opt/homebrew/opt/lld@22
METAL="$ROOT/tmp/metal"

# The Metal backend is in no release yet, so both are pinned to commits.
fetch() {
    [ -d "$METAL/$1/.git" ] || git clone "$2" "$METAL/$1"
    git -C "$METAL/$1" checkout --quiet --detach "$3"
}
mkdir -p "$METAL" "$BASE/home" "$BASE/tmpdir" "$LOGS"
fetch AdaptiveCpp https://github.com/AdaptiveCpp/AdaptiveCpp.git 5e9d897e
fetch metal-cpp https://github.com/apple/metal-cpp.git release/metal-cpp_macOS27.0.1_iOS27.0.1
for patch in "$ROOT"/baseline/patches/acpp/*.patch; do
    # Skip patches that are already applied.
    git -C "$METAL/AdaptiveCpp" apply --reverse --check "$patch" 2>/dev/null || git -C "$METAL/AdaptiveCpp" apply "$patch"
done

clean() {
    env -i \
        HOME="$BASE/home" \
        TMPDIR="$BASE/tmpdir" \
        PATH="$LLVM/bin:$TOOLS/bin:$TOOLS/venv/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
        SDKROOT="$(/usr/bin/xcrun --show-sdk-path)" \
        "$@"
}

clean cmake -S "$METAL/AdaptiveCpp" -B "$METAL/build" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$METAL/acpp" \
    -DCMAKE_C_COMPILER="$LLVM/bin/clang" \
    -DCMAKE_CXX_COMPILER="$LLVM/bin/clang++" \
    -DLLVM_DIR="$LLVM/lib/cmake/llvm" \
    -DACPP_COMPILER_FEATURE_PROFILE=full \
    -DACPP_LLD_PATH="$LLD/bin/ld64.lld" \
    -DWITH_METAL_BACKEND=ON \
    -DMETAL_INCLUDE_DIR="$METAL/metal-cpp" \
    -DWITH_CUDA_BACKEND=OFF \
    -DWITH_ROCM_BACKEND=OFF \
    -DWITH_OPENCL_BACKEND=OFF \
    -DWITH_LEVEL_ZERO_BACKEND=OFF \
    -DOpenMP_ROOT="$INSTALL" \
    > "$LOGS/acpp-metal-configure.log" 2>&1 || { tail -30 "$LOGS/acpp-metal-configure.log"; exit 1; }

clean cmake --build "$METAL/build" --target install --parallel "$(/usr/sbin/sysctl -n hw.ncpu)" \
    > "$LOGS/acpp-metal-build.log" 2>&1 || { grep -m 10 -B3 "error:" "$LOGS/acpp-metal-build.log"; tail -15 "$LOGS/acpp-metal-build.log"; exit 1; }
