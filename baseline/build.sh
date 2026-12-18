#!/bin/bash
# Builds the upstream AliceVision baseline (INSTALL_macOS.md) in a clean environment.
# Usage: baseline/build.sh [configure|build|install|test|alicevision]...   (default: the first three)
set -euo pipefail
source "$(dirname "$0")/env.sh"

mkdir -p "$BUILD" "$INSTALL" "$LOGS" "$BASE/home" "$BASE/tmpdir"

# Nothing is inherited from the calling shell.
clean() {
    env -i \
        HOME="$BASE/home" \
        TMPDIR="$BASE/tmpdir" \
        PATH="$TOOLS/bin:$TOOLS/venv/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
        MACOSX_DEPLOYMENT_TARGET="$(/usr/bin/sw_vers -productVersion)" \
        CC=/usr/bin/clang \
        CXX=/usr/bin/clang++ \
        PKG_CONFIG="$TOOLS/bin/pkg-config" \
        PKG_CONFIG_LIBDIR="$INSTALL/lib/pkgconfig:$INSTALL/share/pkgconfig" \
        CMAKE_TOOLCHAIN_FILE="$ROOT/baseline/isolation.cmake" \
        "$@"
}

# DepthMap, PopSift and every other CUDA part are deferred. SWIG bindings are only
# needed by Meshroom. PhotometricStereo and ONNX are off upstream but are enabled
# here, because the port covers their executables too.
configure() {
    clean cmake -S "$SRC" -B "$BUILD" \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX="$INSTALL" \
        -DPython_EXECUTABLE="$TOOLS/venv/bin/python" \
        -DPython3_EXECUTABLE="$TOOLS/venv/bin/python" \
        -DALICEVISION_BUILD_DEPENDENCIES=ON \
        -DAV_BUILD_DEPENDENCIES_PARALLEL=0 \
        -DAV_BUILD_SWIG=OFF \
        -DAV_BUILD_ONNXRUNTIME=ON \
        -DALICEVISION_USE_ONNX=ON \
        -DALICEVISION_USE_CUDA=OFF \
        -DALICEVISION_BUILD_PHOTOMETRICSTEREO=ON \
        -DALICEVISION_BUILD_TESTS=ON \
        -DALICEVISION_INSTALL_SENSORDB=ON \
        -DALICEVISION_INSTALL_VOCTREE=ON
}
# No --parallel: AV_BUILD_DEPENDENCIES_PARALLEL handles it.
build() { clean cmake --build "$BUILD"; }
install_() { clean cmake --install "$BUILD"; }
# Recompiles and installs AliceVision alone, without looking at the dependencies.
alicevision() { clean cmake --build "$BUILD/aliceVision_build" --target install --parallel "$(/usr/sbin/sysctl -n hw.ncpu)"; }
run_tests() { clean ctest --test-dir "$BUILD/aliceVision_build" -j 8 --timeout 600 --output-on-failure; }

steps=("$@")
[ ${#steps[@]} -gt 0 ] || steps=(configure build install)
for step in "${steps[@]}"; do
    echo "== $step (log: $LOGS/$step.log)"
    case "$step" in
        configure) configure ;;
        build) build ;;
        install) install_ ;;
        test) run_tests ;;
        alicevision) alicevision ;;
        *) echo "unknown step: $step" >&2; exit 2 ;;
    esac > "$LOGS/$step.log" 2>&1 || { tail -40 "$LOGS/$step.log"; exit 1; }
done
