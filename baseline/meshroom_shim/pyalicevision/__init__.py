"""Stands in for AliceVision's Python bindings, which the baseline is built without.

Only what Meshroom needs up to the sparse reconstruction is here:
`parallelization`, copied from upstream by `meshroom.sh setup`, and enough of
`sfmData` and `sfmDataIO` to count the views of a JSON `.sfm` file.
"""
