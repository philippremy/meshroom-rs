//! One bundle adjustment of a scene with the port's solver, reporting every iteration. It
//! prints what `baseline/bundle_adjust.cpp` prints for upstream's; see
//! `baseline/compare_bundle_adjustment.py`.
//!
//! `bundle_adjust <input> <output> <threads> [<jacobian dump>]`

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};
use av_sfm::bundle::{BundleOptions, States, adjust, linearize};
use av_sfmdata::Parts;
use av_solver::{Linearization, Termination};

fn dump(path: &str, system: &Linearization) -> Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    for count in [system.residuals.len(), system.columns, system.values.len()] {
        out.write_all(&(count as u64).to_le_bytes())?;
    }
    for &v in system.offsets.iter().chain(&system.indices) {
        out.write_all(&(v as i32).to_le_bytes())?;
    }
    for v in system.values.iter().chain(&system.residuals) {
        out.write_all(&v.to_le_bytes())?;
    }
    Ok(out.flush()?)
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, threads, rest @ ..] = arguments.as_slice() else {
        anyhow::bail!("usage: bundle_adjust <input> <output> <threads> [<jacobian dump>]");
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads.parse()?)
        .build_global()?;
    let mut data = av_sfmdata::load(Path::new(input)).with_context(|| input.clone())?;
    let options = BundleOptions::default();
    if let Some(path) = rest.first() {
        dump(path, &linearize(&data, &options)?)?;
    }

    let summary = adjust(&mut data, &options, &States::default())?;
    for (number, it) in summary.iterations.iter().enumerate() {
        println!(
            "iteration {number} cost {:e} change {:e} gradient {:e} step {:e} quality {:e} radius {:e} valid {} successful {}",
            it.cost,
            it.cost_change,
            it.gradient_max_norm,
            it.step_norm,
            it.relative_decrease,
            it.radius,
            u8::from(it.valid),
            u8::from(it.successful),
        );
    }
    let termination = match summary.termination {
        Termination::Convergence => "CONVERGENCE",
        Termination::NoConvergence => "NO_CONVERGENCE",
        Termination::Failure => "FAILURE",
    };
    println!("termination {termination}: {}", summary.message);
    println!(
        "residuals {} initial {:e} final {:e} seconds {:.3} jacobian {:.3} residual {:.3} linear {:.3}",
        summary.residuals,
        summary.initial_cost,
        summary.final_cost,
        summary.total_time.as_secs_f64(),
        summary.jacobian_time.as_secs_f64(),
        summary.residual_time.as_secs_f64(),
        summary.linear_time.as_secs_f64(),
    );
    av_sfmdata::save(&data, Path::new(output), Parts::ALL)?;
    Ok(())
}
