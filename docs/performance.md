# Making it faster

Where time can be saved without changing a result. These are proposals, nothing is built yet. **This analysis is not complete:** the reconstruction of cameras and the GPU were measured, the rest of the code is still to be read. The [details](agents/performance.md) have designs and measurements.

## Worth doing

- **Adding cameras to a scene (`StructureFromMotion`): about 3 to 4 times faster.** Three quarters of its time go into finding the position of one new photo at a time, on a single processor core. A prototype does this 21 times faster with exactly the same result for all 41 test photos.

## Not worth doing on a Mac

- **Comparing features on the GPU.** The result is exactly that of the processor, but an M4 Pro's GPU needs 2.4 times as long as its processor cores. A large graphics card was not tested.

## A crate of our own for the GPU

It works in a small prototype: new GPU code needs no unsafe parts of its own, and errors of the GPU can be handled instead of ending the program. It makes nothing faster by itself, but the next GPU algorithm easier to write.
