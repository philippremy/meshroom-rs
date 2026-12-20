#!/bin/bash
# Builds upstream's depth map programs with the SYCL backend. Needs the finished baseline
# (build.sh). The baseline's own build tree and install prefix are not touched.
#
#   build_sycl.sh metal      on the GPU, kernels in float (needs setup_acpp_metal.sh)
#   build_sycl.sh omp        on the CPU, upstream's code as it is (needs `brew install adaptivecpp`)
#   build_sycl.sh omp-float  on the CPU, kernels in float: shows what the float changes alone do
set -euo pipefail
source "$(dirname "$0")/env.sh"

HOMEBREW_OMP=/opt/homebrew/opt/libomp
ACPP="$BASE/acpp"
FLAGS=
case "${1:-}" in
    metal)
        ACPP="$ROOT/tmp/metal/acpp"
        SYCL_BUILD="$BUILD/aliceVision_metal"
        FLAGS=-DALICEVISION_SYCL_NO_FP64
        TARGET_ARGS=(-DACPP_TARGETS=generic) ;;
    omp)
        SYCL_BUILD="$BUILD/aliceVision_sycl"
        TARGET_ARGS=(-DACPP_TARGETS=omp -DACPP_CPU_CXX=/usr/bin/clang++) ;;
    omp-float)
        SYCL_BUILD="$BUILD/aliceVision_sycl_float"
        FLAGS=-DALICEVISION_SYCL_NO_FP64
        TARGET_ARGS=(-DACPP_TARGETS=omp -DACPP_CPU_CXX=/usr/bin/clang++) ;;
    *)
        echo "usage: $0 metal|omp|omp-float" >&2
        exit 2 ;;
esac
LOG="$LOGS/sycl-$1"

# A copy of AdaptiveCpp that uses the baseline's OpenMP runtime: with Homebrew's, a program
# would load two OpenMP runtimes.
if [ "$ACPP" = "$BASE/acpp" ] && [ ! -d "$ACPP" ]; then
    cp -R "$(cd /opt/homebrew/opt/adaptivecpp && pwd -P)" "$ACPP"
    chmod -R u+w "$ACPP"
    sed -i '' -e "s|$HOMEBREW_OMP/include|$INSTALL/include|g" \
        -e "s|$HOMEBREW_OMP/lib/libomp.dylib|$INSTALL/lib/libomp.dylib|g" "$ACPP/etc/AdaptiveCpp/acpp-core.json"
    for library in libacpp-rt libacpp-common; do
        install_name_tool -id "$ACPP/lib/$library.dylib" "$ACPP/lib/$library.dylib" 2>/dev/null
    done
    install_name_tool -change "$HOMEBREW_OMP/lib/libomp.dylib" "$INSTALL/lib/libomp.dylib" \
        "$ACPP/lib/hipSYCL/librt-backend-omp.dylib" 2>/dev/null
    codesign -f -s - "$ACPP"/lib/libacpp-{rt,common}.dylib "$ACPP/lib/hipSYCL/librt-backend-omp.dylib" 2>/dev/null
fi

clean() {
    env -i \
        HOME="$BASE/home" \
        TMPDIR="$BASE/tmpdir" \
        PATH="$TOOLS/bin:$TOOLS/venv/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
        MACOSX_DEPLOYMENT_TARGET="$(/usr/bin/sw_vers -productVersion)" \
        PKG_CONFIG="$TOOLS/bin/pkg-config" \
        PKG_CONFIG_LIBDIR="$INSTALL/lib/pkgconfig:$INSTALL/share/pkgconfig" \
        CMAKE_TOOLCHAIN_FILE="$ROOT/baseline/isolation.cmake" \
        "$@"
}

# The arguments the superbuild gave AliceVision, so both builds see the same dependencies.
args=()
while IFS= read -r arg; do
    case "$arg" in
        -DCMAKE_INSTALL_PREFIX*|-DALICEVISION_BUILD_TESTS=*) ;;
        -D*) args+=("$arg") ;;
    esac
done < <(tr ';' '\n' < "$BUILD/aliceVision-prefix/tmp/aliceVision-cfgcmd.txt")

echo "== configure (log: $LOG-configure.log)"
clean cmake -S "$SRC" -B "$SYCL_BUILD" "${args[@]}" \
    -DCMAKE_INSTALL_PREFIX="$BASE/install_sycl" \
    -DALICEVISION_BUILD_TESTS=OFF \
    -DALICEVISION_USE_SYCL=ON \
    -DALICEVISION_DEPTHMAP_BACKEND=SYCL \
    -DAdaptiveCpp_DIR="$ACPP/lib/cmake/AdaptiveCpp" \
    -DCMAKE_CXX_FLAGS="$FLAGS" \
    "${TARGET_ARGS[@]}" \
    > "$LOG-configure.log" 2>&1 || { tail -40 "$LOG-configure.log"; exit 1; }

echo "== build (log: $LOG-build.log)"
clean cmake --build "$SYCL_BUILD" --parallel "$(/usr/sbin/sysctl -n hw.ncpu)" \
    --target aliceVision_depthMapEstimation_exe aliceVision_depthMapFiltering_exe \
    > "$LOG-build.log" 2>&1 || { grep -m 20 -B3 "error:" "$LOG-build.log"; tail -15 "$LOG-build.log"; exit 1; }
