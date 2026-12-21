#!/bin/zsh
# Makes tmp/bundle/Meshroom.app: Meshroom and the alicevision executable with
# its aliceVision_<name> links in Contents/MacOS, and AliceVision's data laid
# out as an installation in Contents/Resources/aliceVision, which Meshroom
# finds at start (src/bundle.rs). cargo-packager assembles the bundle; the
# links, the icon and the signature are added after it, as it copies links as
# files and has no step after assembling.
#
# Settings, from the environment:
#   ALICEVISION_INSTALL  an upstream installation whose share/aliceVision and
#                        share/meshroom are bundled (default: the baseline's,
#                        tmp/baseline/install)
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
rm -rf $stage $app
mkdir -p $stage/bin $stage/aliceVision/share/aliceVision $stage/aliceVision/share/meshroom
cp $target/release/meshroom $stage/bin/Meshroom
cp $target/release/alicevision $stage/bin/alicevision
# Hard links where possible: the vocabulary tree alone is 254 MB.
put() { ln -f $1 $2 2>/dev/null || cp $1 $2 }
put $data/cameraSensors.db $stage/aliceVision/share/aliceVision/
put $data/config.ocio $stage/aliceVision/share/aliceVision/
cp -RL $data/luts $stage/aliceVision/share/aliceVision/
for notice in $data/COPYING.md $data/LICENSE-*.md(N); do
    cp $notice $stage/aliceVision/share/aliceVision/
done
if [[ -f $data/vlfeat_K80L3.SIFT.tree ]]; then
    put $data/vlfeat_K80L3.SIFT.tree $stage/aliceVision/share/aliceVision/
else
    echo "warning: no vocabulary tree in $data: ImageMatching will need ALICEVISION_VOCTREE" >&2
fi
templates=($install/share/meshroom/*.mgt(N))
(( ${#templates} )) || { echo "no templates in $install/share/meshroom" >&2; exit 1; }
cp $templates $stage/aliceVision/share/meshroom/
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
