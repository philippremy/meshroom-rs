# Colors by a chart

`colorCheckerDetection` and `colorCheckerCorrection` make up Meshroom's template for the colors. `av-calibration/src/color_checker` finds charts as OpenCV's module `mcc` does: patches are areas darker or lighter than what is around them (`prepare.rs`, `contours.rs`), groups of them get a grid, and the colors say which way up the chart is and whether it is one (`search.rs`). The correction is OpenCV's too: a gain, one for each channel, or a matrix that makes the patches' differences in CIE L\*a\*b\* smallest (`correct.rs`).

`baseline/compare_color_checkers.py` compares both with OpenCV on 24 made-up pictures with 28 charts. The outlines are usually 7.7 % of a patch off the true ones (OpenCV's 8.4 %); what is measured is the middle half of each patch. Corrections for 40 made-up cameras are the same to 1.4e-12. On OpenCV's own test photo of a classic chart, the corners are within 2 pixels of OpenCV's; its pictures of the Digital SG and the Vinyl chart are found, too.

`plugins/alicevision/tests/color_checkers.rs` computes the template through Meshroom's engine (`cargo test --release -p alicevision --test color_checkers -- --ignored`, seconds): a second photo under the same light gets its true colors back.
