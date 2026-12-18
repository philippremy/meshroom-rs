//! Work split by rows. Each row is computed by itself and results keep their order, so
//! the number of threads does not change them.

use rayon::prelude::*;

/// Smaller images are not worth splitting.
pub(super) const PARALLEL_PIXELS: usize = 1 << 16;

/// Calls `work` for every row of `out`, with the row's index. `scratch` makes what a
/// thread can reuse between rows.
pub(super) fn for_rows<T: Send, S>(
    out: &mut [T],
    width: usize,
    scratch: impl Fn() -> S + Sync + Send,
    work: impl Fn(&mut S, usize, &mut [T]) + Sync + Send,
) {
    if out.len() >= PARALLEL_PIXELS {
        out.par_chunks_exact_mut(width)
            .enumerate()
            .for_each_init(scratch, |state, (y, row)| work(state, y, row));
    } else {
        let mut state = scratch();
        for (y, row) in out.chunks_exact_mut(width).enumerate() {
            work(&mut state, y, row);
        }
    }
}

/// Appends to `found` what `work` finds in each of `rows` rows, in row order.
pub(super) fn collect_rows<T: Send>(
    found: &mut Vec<T>,
    rows: usize,
    parallel: bool,
    work: impl Fn(usize, &mut Vec<T>) + Sync + Send,
) {
    if parallel {
        found.par_extend((0..rows).into_par_iter().flat_map_iter(|row| {
            let mut of_row = Vec::new();
            work(row, &mut of_row);
            of_row
        }));
    } else {
        for row in 0..rows {
            work(row, found);
        }
    }
}
