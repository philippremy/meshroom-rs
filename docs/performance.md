# Making it faster

Where time can be saved without changing a result. These are proposals, nothing is built yet. The [details](agents/performance/README.md) have designs, prototypes and measurements.

The figures are from one Mac (M4 Pro) and mostly from 41 photos. Single steps were measured with prototypes that gave exactly the results of today. Times of whole programs are estimates.

## Reconstruction

| Program | Now | Afterwards, about |
| --- | --- | --- |
| Adding cameras (`sfmExpanding`) | 40 s | 11 s |
| Matching features (`featureMatching`) | 44 s | 24 s |
| Finding features (`featureExtraction`) | 14 s | 8 s |
| Undistorting photos (`exportImages`) | 13 s | 9.5 s |
| Texturing, 6 photos | 4.7 s | 2.4 s |
| Meshing, 6 photos | 3.5 s | 2.1 s |

- **Adding cameras** spends three quarters of its time on finding the position of one photo at a time, on a single processor core.
- **Matching and finding features** use all cores already, but their innermost loops can do several numbers at once.
- **Repairing a mesh** looks at every point again and again. Looking only at the faulty ones is 65 to 97 times faster.
- **Depth maps** make the GPU wait while photos are read. Reading the next ones meanwhile should save up to a fifth with `downscale` 4, and less than a tenth with 2.

## Large projects

Some steps are harmless with 41 photos and grow out of proportion with thousands:

- Writing a scene in Meshroom's default format: 6.4 s for 8,000 photos, 0.8 s with a small change. A second one, of three lines, saves over a minute at 3,000 photos with their points.
- Checks after each group of added cameras: over two hours in all with 10,000 photos, by estimate; 15 to 40 minutes would do.
- Meshroom's window reads whole scenes only to count photos, about half a second at every change with 10,000 photos.
- Finding a project's images takes a second for 10,000 photos, and is repeated for every 12 of them.

## Panoramas, calibration and the rest

- **Blending a panorama** is the step everything waits for: 184 s for 16 photos at 12,000 pixels. It computes much that is thrown away; about 25 s would do.
- **Finding checkerboards** in photos with much texture: 112 s for 12 photos, about 20 s with a better search.
- Masks, HDR, noise reduction and previews of scenes have smaller steps that can be several times faster.

## The GPU

- **Little else is worth moving there on a Mac.** After the changes above most other steps are so short that sending the data costs as much. Comparing features on an M4 Pro's GPU takes 2.4 times as long as on its processor. A large graphics card was not tested.
- **A crate of our own for the GPU** works as a small prototype: new GPU code needs no unsafe parts of its own, and errors of the GPU can be handled instead of ending the program. It makes nothing faster by itself, but the next GPU algorithm easier to write.

## Not worth doing

- Computing several nodes at once: most templates are one long chain, and the slow steps use all cores already.
- Other compiler settings: there is nothing left to turn on.

## Open questions

- One change makes a part of meshing more than twice as fast. The result was the same in all 17 tests, but rounding could in theory change it. Is that good enough?
- A faster compression library (`zlib-rs`) would make writing EXR files quicker. The pixels stay the same, the files' bytes do not. Should it become a dependency?
