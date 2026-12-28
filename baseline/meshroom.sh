#!/bin/bash
# Runs upstream Meshroom on the baseline build, as the reference for a port.
# Usage: baseline/meshroom.sh setup            fetch sources, make the Python environment
#        baseline/meshroom.sh run [args...]    start Meshroom
#        baseline/meshroom.sh shots <what>     save screenshots (see meshroom_shots.py)
#        baseline/meshroom.sh export <dir>     write the node descriptions for meshroom-core
#        baseline/meshroom.sh reference <dir>  record what upstream computes, for its tests
#        baseline/meshroom.sh edits <dir>      record what upstream saves after edits
# Everything goes to tmp/meshroom, including Meshroom's settings and caches.
set -euo pipefail
source "$(dirname "$0")/env.sh"

MESHROOM_URL=https://github.com/alicevision/Meshroom.git
MESHROOM_COMMIT=32a9247235a62e9bab3d874cd04553e0ff3b5ca1 # develop, 2026-12-18
# Not built, only read: the C++ Qt plugin behind the image and 3D viewers.
QTAV_URL=https://github.com/alicevision/QtAliceVision.git
QTAV_COMMIT=145b6c6dc485567039e8b2e9a15ddcb2c0e7db16 # 2026-12-09
PYSIDE=6.12.0
# AliceVision's release has newer versions of these nodes and templates than the pinned commit.
AV_RELEASE=v3.4.0
RELEASE_NODES=(CheckerboardDetection DistortionCalibration PrepareDenseScene)
RELEASE_TEMPLATES=(cameraTracking cameraTrackingDepth cameraTrackingLidarWithMeshResection
    distortionCalibration nodalCameraTracking photogrammetryAndCameraTracking)

MR="$TMP/meshroom"
MRSRC="$TMP/upstream/Meshroom"
VENV="$MR/venv"
NODES="$MR/share/meshroom"

fetch() { # url commit dir
    [ -d "$3/.git" ] && return
    git clone "$1" "$3"
    git -C "$3" checkout --detach "$2"
}

# AliceVision's nodes and templates, those of the release in place of the older ones.
nodes() {
    git -C "$SRC" rev-parse -q --verify "refs/tags/$AV_RELEASE" >/dev/null ||
        git -C "$SRC" fetch --depth 1 origin tag "$AV_RELEASE"
    mkdir -p "$MR/share"
    git -C "$SRC" archive "$UPSTREAM_COMMIT" meshroom | tar -x -C "$MR/share"
    local name files=()
    for name in "${RELEASE_NODES[@]}"; do files+=("meshroom/aliceVision/$name.py"); done
    for name in "${RELEASE_TEMPLATES[@]}"; do files+=("meshroom/$name.mgt"); done
    git -C "$SRC" archive "$AV_RELEASE" "${files[@]}" | tar -x -C "$MR/share"
}

setup() {
    fetch "$MESHROOM_URL" "$MESHROOM_COMMIT" "$MRSRC"
    fetch "$QTAV_URL" "$QTAV_COMMIT" "$TMP/upstream/QtAliceVision"
    local uv="$TOOLS/venv/bin/uv"
    command -v "$uv" >/dev/null || uv=uv
    [ -d "$VENV" ] || "$uv" venv --python 3.12 "$VENV"
    # Meshroom's runtime requirements.
    "$uv" pip install --python "$VENV/bin/python" \
        "PySide6==$PYSIDE" "psutil>=5.6.7" "packaging>=22.0" "pyseq==0.9.0" "truststore>=0.10.0"
    # The baseline has no bindings (SWIG is off): see meshroom_shim.
    mkdir -p "$MR/shim"
    cp -R "$ROOT/baseline/meshroom_shim/pyalicevision" "$MR/shim/"
    cp "$SRC/src/aliceVision/python/parallelization.py" "$MR/shim/pyalicevision/"
    nodes
}

meshroom_env() {
    mkdir -p "$MR/home" "$MR/tmpdir" "$MR/thumbnails" "$MR/plugins"
    env -i HOME="$MR/home" TMPDIR="$MR/tmpdir" MESHROOM_TEMP_PATH="$MR/tmpdir" \
        MESHROOM_THUMBNAIL_DIR="$MR/thumbnails" MESHROOM_LOCAL_PLUGINS_PATH="$MR/plugins" \
        LANG=en_US.UTF-8 PATH="$INSTALL/bin:/usr/bin:/bin" PYTHONPATH="$MRSRC:$MR/shim" \
        PYTHONDONTWRITEBYTECODE=1 ALICEVISION_ROOT="$INSTALL" \
        ALICEVISION_SENSOR_DB="$INSTALL/share/aliceVision/cameraSensors.db" \
        ALICEVISION_VOCTREE="$INSTALL/share/aliceVision/vlfeat_K80L3.SIFT.tree" \
        ALICEVISION_LENS_PROFILE_INFO= \
        MESHROOM_NODES_PATH="$NODES" \
        MESHROOM_PIPELINE_TEMPLATES_PATH="$NODES" \
        MESHROOM_OUTPUT_QML_WARNINGS=1 "$@"
}

case "${1:-}" in
    setup) setup ;;
    run) shift; meshroom_env "$VENV/bin/python" "$ROOT/baseline/meshroom_shots.py" "$MR" run "$@" ;;
    shots) shift; meshroom_env "$VENV/bin/python" "$ROOT/baseline/meshroom_shots.py" "$MR" "$@" ;;
    export) shift; meshroom_env "$VENV/bin/python" "$ROOT/baseline/meshroom_export_nodes.py" "$@" ;;
    reference) shift; meshroom_env "$VENV/bin/python" "$ROOT/baseline/meshroom_reference.py" "$@" ;;
    edits) shift; meshroom_env "$VENV/bin/python" "$ROOT/baseline/meshroom_edits.py" "$@" ;;
    *) sed -n '2,9p' "$0"; exit 2 ;;
esac
