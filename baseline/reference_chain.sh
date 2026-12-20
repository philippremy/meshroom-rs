#!/bin/bash
# Continues the reference outputs along Meshroom's photogrammetry chain, with its settings,
# into <set>/chain. Outputs that exist are left alone.
# Usage: baseline/reference_chain.sh [mini3|mini6]...   (after baseline/reference.sh)
set -euo pipefail
source "$(dirname "$0")/env.sh"

# av <program> <output that shows it has run> <arguments>...
av() {
    local program="$1" product="$2"
    shift 2
    [ -e "$product" ] && return
    echo "-- $program"
    env -i HOME="$BASE/home" TMPDIR="$BASE/tmpdir" ALICEVISION_ROOT="$INSTALL" OMP_NUM_THREADS=1 \
        "$INSTALL/bin/aliceVision_$program" "$@" >"$OUT/logs/$program.log" 2>&1 ||
        { tail -20 "$OUT/logs/$program.log"; rm -f "$product"; exit 1; }
}

sets=("$@")
[ ${#sets[@]} -gt 0 ] || sets=(mini3 mini6)
for set in "${sets[@]}"; do
    IN="$BASE/reference/$set"
    OUT="$IN/chain"
    mkdir -p "$OUT/logs" "$OUT/relativePoses"
    echo "== $set -> $OUT"
    av tracksBuilding "$OUT/tracks.json" --input "$IN/cameraInit.sfm" --featuresFolders "$IN/features" \
        --matchesFolders "$IN/matches" --filterTrackForks False --output "$OUT/tracks.json"
    av relativePoseEstimating "$OUT/relativePoses/pairs_0.json" --input "$IN/cameraInit.sfm" \
        --tracksFilename "$OUT/tracks.json" --imagePairsList "$IN/imagePairs.txt" --minInliers 100 \
        --output "$OUT/relativePoses"
    av sfmBootstrapping "$OUT/bootstrap.usda" --input "$IN/cameraInit.sfm" --tracksFilename "$OUT/tracks.json" \
        --method classic --pairs "$OUT/relativePoses" --output "$OUT/bootstrap.usda" \
        --outputViewsAndPoses "$OUT/cameras.sfm"
    av sfmExpanding "$OUT/expanded.sfm" --input "$OUT/bootstrap.usda" --tracksFilename "$OUT/tracks.json" \
        --output "$OUT/expanded.sfm"
done
