#!/bin/zsh
# Makes tmp/bundle/Meshroom.app: Meshroom and the alicevision executable with
# its aliceVision_<name> links in Contents/MacOS, and AliceVision's data in
# Contents/Resources, where Meshroom finds it at start (src/bundle.rs):
#   cameraSensors.db, config.ocio and its luts, templates/*.mgt, licenses/,
#   and vlfeat_K80L3.SIFT.tree only if asked for: Meshroom downloads it when
#   a node needs it (Downloads, meshroom-core/src/downloads.rs).
# cargo-packager assembles the bundle; the links, the icon and the signature
# are added after it, as it copies links as files and has no step after
# assembling.
#
# Settings, from the environment:
#   ALICEVISION_INSTALL  an upstream installation whose share/aliceVision and
#                        share/meshroom are bundled (default: the baseline's,
#                        tmp/baseline/install)
#   BUNDLE_VOCTREE=1     bundle the vocabulary tree too (266 MB)
#   CARGO_TARGET_DIR     Cargo's output (default: tmp/target)
#   CODESIGN_IDENTITY    a signing identity; ad hoc ("-") by default
# The icon is crates/meshroom/bundle/Meshroom.icon (Icon Composer) or
# Meshroom.icns, if there is one.
set -euo pipefail

here=${0:A:h}
root=${here:h:h:h}
install=${ALICEVISION_INSTALL:-$root/tmp/baseline/install}
target=${CARGO_TARGET_DIR:-$root/tmp/target}
out=$root/tmp/bundle
stage=$out/stage
app=$out/Meshroom.app
identity=${CODESIGN_IDENTITY:--}

data=$install/share/aliceVision
[[ -f $data/cameraSensors.db ]] || { echo "no $data/cameraSensors.db: set ALICEVISION_INSTALL" >&2; exit 1; }

echo "== Building"
CARGO_TARGET_DIR=$target cargo build --release --manifest-path $root/Cargo.toml -p meshroom -p alicevision

echo "== Staging"
resources=$stage/resources
rm -rf $stage $app
mkdir -p $stage/bin $resources/templates $resources/licenses
cp $target/release/meshroom $stage/bin/Meshroom
cp $target/release/alicevision $stage/bin/alicevision
# Hard links where possible: the vocabulary tree alone is 266 MB.
put() { ln -f $1 $2 2>/dev/null || cp $1 $2 }
put $data/cameraSensors.db $resources/
put $data/config.ocio $resources/
cp -RL $data/luts $resources/
for notice in $data/COPYING.md $data/LICENSE-*.md(N); do
    cp $notice $resources/licenses/
done
if [[ ${BUNDLE_VOCTREE:-0} == 1 ]]; then
    [[ -f $data/vlfeat_K80L3.SIFT.tree ]] || { echo "no vocabulary tree in $data" >&2; exit 1; }
    put $data/vlfeat_K80L3.SIFT.tree $resources/
fi
templates=($install/share/meshroom/*.mgt(N))
(( ${#templates} )) || { echo "no templates in $install/share/meshroom" >&2; exit 1; }
cp $templates $resources/templates/
find $stage -name .DS_Store -delete

echo "== Packaging"
(cd $here/.. && cargo packager --release --formats app \
    --binaries-dir $stage/bin --out-dir $out)

echo "== Finishing"
macos=$app/Contents/MacOS
resources=$app/Contents/Resources
# The programs Meshroom calls by name, as the build makes them next to alicevision.
grep -v '^\s*\(#\|$\)' $root/crates/alicevision/programs.list | while read -r name module; do
    ln -s alicevision $macos/aliceVision_$name
done
plist=$app/Contents/Info.plist
if [[ -d $here/Meshroom.icon ]]; then
    # Icon Composer's format: compiled into Assets.car, with an .icns for
    # older systems.
    xcrun actool $here/Meshroom.icon --compile $resources --app-icon Meshroom \
        --platform macosx --target-device mac --minimum-deployment-target 13.0 \
        --output-partial-info-plist $out/icon.plist --output-format human-readable-text \
        --warnings --errors > $out/actool.log
    plutil -replace CFBundleIconName -string Meshroom $plist
    plutil -replace CFBundleIconFile -string Meshroom $plist
elif [[ -f $here/Meshroom.icns ]]; then
    cp $here/Meshroom.icns $resources/Meshroom.icns
    plutil -replace CFBundleIconFile -string Meshroom $plist
fi
find $app -name .DS_Store -delete
# The executable inside first, then the bundle, which seals the links and
# the resources.
signing=()
[[ $identity == - ]] || signing=(--options runtime --timestamp)
codesign --force --sign $identity $signing $macos/alicevision
codesign --force --sign $identity $signing $app
codesign --verify --strict --deep $app

echo "== Done: $app ($(du -sh $app | cut -f1))"
