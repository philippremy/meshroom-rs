#!/bin/bash
# Writes the versions of upstream's programs, which a test compares with the port's: those of the
# commit the port follows, or of the release 3.4.0 where that is ahead.
set -euo pipefail
source "$(dirname "$0")/env.sh"
OUT="$ROOT/plugins/alicevision/tests/data/upstream_versions.txt"
for revision in "$UPSTREAM_COMMIT" v3.4.0; do
    git -C "$SRC" grep -E '^#define ALICEVISION_SOFTWARE_VERSION_(MAJOR|MINOR) ' "$revision" -- src/software
done | sed -E 's/^([^:]*):.*\/main_([A-Za-z0-9_]+)\.cpp:#define ALICEVISION_SOFTWARE_VERSION_(MAJOR|MINOR) +([0-9]+).*/\1 \2 \3 \4/' |
    awk '{ v[$1 " " $2, $3] = $4; seen[$1 " " $2] = $2 }
         END { for (k in seen) if ((k, "MAJOR") in v && (k, "MINOR") in v) print seen[k], v[k, "MAJOR"], v[k, "MINOR"] }' |
    sort -k1,1 -k2,2nr -k3,3nr | awk '!done[$1]++ { print $1, $2 "." $3 }' > "$OUT"
echo "$(wc -l < "$OUT" | tr -d ' ') programs in $OUT"
