#!/bin/bash
# Runs the baseline on the Monstree images and keeps the outputs as references for the port.
# Usage: baseline/reference.sh [mini3|mini6|full]...   (default: mini3 mini6)
set -euo pipefail
source "$(dirname "$0")/env.sh"

DATA="$ROOT/tmp/datasets/monstree"
if [ ! -d "$DATA" ]; then
    git clone https://github.com/alicevision/dataset_monstree.git "$DATA"
fi

av() {
    local program="$1"
    shift
    echo "-- $program"
    env -i HOME="$BASE/home" TMPDIR="$BASE/tmpdir" ALICEVISION_ROOT="$INSTALL" \
        ${THREADS:+OMP_NUM_THREADS="$THREADS"} "$INSTALL/bin/aliceVision_$program" "$@" >"$OUT/logs/$program.log" 2>&1 ||
        { tail -20 "$OUT/logs/$program.log"; exit 1; }
}

sets=("$@")
[ ${#sets[@]} -gt 0 ] || sets=(mini3 mini6)
for set in "${sets[@]}"; do
    OUT="$BASE/reference/$set"
    mkdir -p "$OUT/logs" "$OUT/features" "$OUT/matches"
    echo "== $set -> $OUT"
    av cameraInit --imageFolder "$DATA/$set" --sensorDatabase "$INSTALL/share/aliceVision/cameraSensors.db" \
        --output "$OUT/cameraInit.sfm"
    av featureExtraction --input "$OUT/cameraInit.sfm" --output "$OUT/features"
    av imageMatching --input "$OUT/cameraInit.sfm" --featuresFolders "$OUT/features" --output "$OUT/imagePairs.txt"
    av featureMatching --input "$OUT/cameraInit.sfm" --featuresFolders "$OUT/features" \
        --imagePairsList "$OUT/imagePairs.txt" --output "$OUT/matches"
    # One thread: with more, the result varies from run to run.
    THREADS=1 av incrementalSfM --maxCores=1 --input "$OUT/cameraInit.sfm" --featuresFolders "$OUT/features" \
        --matchesFolders "$OUT/matches" --output "$OUT/sfm.sfm"
    # The same scene in the other formats, as the real libraries write them.
    for format in abc usda ply; do
        # Upstream drops every landmark whose type is not listed here, all of them by default.
        # "sift" is what featureExtraction computes when no type is given.
        av convertSfMFormat --input "$OUT/sfm.sfm" --output "$OUT/converted.$format" --describerTypes sift
    done
    # Into another directory, as Meshroom does: this rewrites the relative folder paths.
    mkdir -p "$OUT/convert"
    av convertSfMFormat --input "$OUT/sfm.sfm" --output "$OUT/convert/sfm.sfm" --describerTypes sift
    python3 -I - "$OUT/sfm.sfm" <<'PY'
import json, sys
s = json.load(open(sys.argv[1]))
print("views %d, intrinsics %d, poses %d, landmarks %d" % tuple(len(s.get(k, [])) for k in ("views", "intrinsics", "poses", "structure")))
PY
done
