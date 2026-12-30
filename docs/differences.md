# Differences from upstream

The port has the same programs, options and files as AliceVision and Meshroom, and the same math. Where results differ, it is for one of these reasons. The [complete list](agents/upstream-quirks.md) has every bug and quirk of upstream that was found, and whether the port keeps it.

## On purpose

- **Bugs are fixed.** Some change results visibly: colors corrected by a chart, tracks that see a point twice in one image, seams between tiles of depth maps, textures with garbage where nothing was drawn.
- **The same input gives the same result,** with any number of threads. Upstream's meshes, textures and bundle adjustment change from run to run.
- **Identifiers** of views and cameras are numbers of our own, as upstream's depend on the system. Files of either are read by the other.
- **Wrong options are errors** in some places where upstream ignores them.

Some quirks are kept, because files or later programs depend on them, or as the results would no longer compare.

## Other libraries

- **Decoding:** HEIC photos and videos are read by the system, RAW files by `rawler`. Colors differ slightly from upstream's, and RAW images can be brighter by up to 18 %.
- **Meshes:** the tetrahedra, simplified meshes and the unwrapping methods LSCM and ABF come from other libraries, so triangles and texture coordinates differ, at the same quality.
- **Matching:** approximate search builds other trees, which find about as many matches.

## Rounding

Where numbers are random or sums long, the last digits decide what is chosen, so results part although the math is the same. There the port differs from upstream about as much as upstream does from itself with the input changed in its last digits.

How this was measured is in the pages on each [topic](agents/README.md).
