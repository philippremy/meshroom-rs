# Images

## HEIC

`av-image/src/heif.rs` has the system decode the photo and reads its size and orientation itself, from the boxes of the file, which count more than EXIF. The pixels are given as stored, as for JPEG, and the metadata's `Orientation` says how to turn them. So photos taken upright and sideways share a camera. Windows and libheif 1.12 always turn the pixels, which is undone.

Before 1.18, libheif refuses the photos of newer iPhones, as extra images and metadata in them belong to two images. Those references are hidden from it (`heif/libheif.rs`). Tried on Ubuntu 22.04, 24.04 and 26.04 and Debian 12: on average, the values are 0.23 of 255 from macOS's on each. On Debian 13 and Fedora an earlier state was tried, which differs only for older versions of libheif.

The 15 photos of a wall as HEIC give the same reconstruction as the JPEGs that the phone made of them: all cameras, and focal lengths 0.2 % apart.

## Camera RAW

`av-image/src/raw.rs` develops RAW files as upstream's default, `LibRawWhiteBalancing`: black and white levels, the camera's white balance with the smallest gain 1 and what exceeds the sensor clipped, demosaicing, then the camera's matrix to linear sRGB; not turned.

**Licence.** `rawler` is under the LGPL-2.1, the rest under the MPL-2.0. Everything under the LGPL has to be behind the feature `lgpl` of `av-image`, passed on by `alicevision` and `meshroom`, all on by default. `cargo build -p alicevision --no-default-features` leaves it out (name the package: a build of the whole workspace turns on `av-image`'s own default), and RAW files are then refused. The packages include the licence's text.

**`rawler`'s parts, not its pipeline.** Its `RawDevelop` balances after demosaicing, interpolates X-Trans linearly and stops the program on sensors it does not know. The port uses its decoders, matrices and demosaicers (PPG for Bayer, Markesteijn for X-Trans, where upstream has AHD and Markesteijn) and does the rest itself.

`baseline/compare_raw.py` compares it with LibRaw 0.22 set as upstream sets it, on nine files from [raw.pixls.us](https://raw.pixls.us) (Apple M4 Pro):

- The three colours agree with LibRaw's to within 0.7 % of each other. The brightness is the same on four files and 1 to 18 % higher on five.
- As sRGB, with that brightness in it, the median difference is 0.0001 to 0.01 (0.024 on the file 18 % brighter). What else differs is the demosaicing of details one pixel wide.
- Developing takes 0.07 to 0.54 s against LibRaw's 0.21 to 7.6 s; reading size and metadata 3 to 65 ms.

## intrinsicsTransforming

`aliceVision_intrinsicsTransforming` (`programs/intrinsics_transforming.rs`) replaces every camera with an ideal pinhole (the focal length and principal point kept, `--scaleFactor` applied, a camera that is not a pinhole given `--fakeFov`) or an equirectangular one, and moves the landmarks' observations and the tracks to where the new camera sees the same ray. It is the step before `exportImages` in Meshroom's photogrammetry graph. On Monstree's six views, with and without `--scaleFactor 0.5 --correctPrincipalPoint true` and with `--type equirectangular`, the output scene equals upstream's to the last digit upstream writes. `python3 -I baseline/compare_intrinsics.py <upstream .sfm> <port .sfm>` compares two outputs.

## exportImages

`aliceVision_exportImages` (`programs/export_images.rs`) reads each photo as linear RGBA (`av-image/src/rgba.rs`, the same colour conversion as upstream's), resamples it to the target camera and writes an EXR. The resampling is per output pixel `source.project(target.backProject(pixel))` with a bilinear sampler, or the mean of the covered source pixels where the map shrinks the image in both directions (`av-image/src/remap.rs`, computed in bands of 32 rows so no full map is held); a target that differs only in its distortion takes upstream's shorter path. On Monstree's six views the pixels are bit-identical to upstream's for the default target, a `--scaleFactor 0.5` target with `--exportFullROD true --evCorrection true` (windows and headers equal, apart from `colorInteropID`), and the output scene equals upstream's up to the digits printed.

The writer (`av-image/src/write.rs`) makes and compresses the scan lines on the program's own rayon threads, from the float pixels, with no planar copy: the library's own parallel writer prepares lines on one thread. Images run side by side, at most `max(2, threads / 4)` at a time and as memory allows: 3 at a time were as fast as 6 and held half the memory (1.5 GB instead of 3.3 GB). Upstream takes 3.7 s and 1.1 GB for six 12-megapixel views with the output on an internal SSD; the port 1.35 s. On the external drive, which writes 30 MB/s, both programs take 11–12 s: the 290 MB of output is the limit.
