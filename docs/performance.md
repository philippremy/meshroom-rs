# Making it faster

Where time can be saved without changing a result. These are proposals, nothing is built yet. **This analysis is not complete:** the reconstruction of cameras, the GPU and Meshroom itself were looked at. Matching, images, panoramas, depth maps, meshing and texturing are still to be read. The [details](agents/performance/README.md) have designs and measurements.

## Worth doing

- **Adding cameras to a scene (`StructureFromMotion`): about 3 to 4 times faster.** Three quarters of its time go into finding the position of one new photo at a time, on a single processor core. A prototype does this 21 times faster with exactly the same result for all 41 test photos.

- **Writing scenes: about 19 times faster, with three lines.** Meshroom's default scene format is written in tiny pieces. With 41 photos that costs almost a second for each step that writes points, with 3,000 more than a minute. The files stay the same.
- **Meshroom with large projects.** At every change of a value the window reads whole scenes only to count their photos: about half a second with 10,000 photos, and seconds once they are reconstructed. Remembering the counts avoids that. Thumbnails, the features overlay and loading large meshes can also be much faster.
- **Depth maps of very large projects.** Finding the images takes a second for 10,000 photos, and is repeated for every 12 of them. A better lookup takes a thousandth of that.

## Not worth doing

- Computing several nodes at once: most templates are one long chain, and the slow steps use all cores already.
- Other compiler settings: there is nothing left to turn on.

## Not worth doing on a Mac

- **Comparing features on the GPU.** The result is exactly that of the processor, but an M4 Pro's GPU needs 2.4 times as long as its processor cores. A large graphics card was not tested.

## A crate of our own for the GPU

It works in a small prototype: new GPU code needs no unsafe parts of its own, and errors of the GPU can be handled instead of ending the program. It makes nothing faster by itself, but the next GPU algorithm easier to write.
