//! The camera's response from samples: upstream's `DebevecCalibrate`, `GrossbergCalibrate` and
//! `LaguerreBACalibration`.

mod debevec;
mod grossberg;
mod laguerre;

pub use debevec::debevec;
pub use grossberg::grossberg;
pub use laguerre::{laguerre, laguerre_function};

#[cfg(test)]
#[path = "../tests/unit/calibration.rs"]
mod tests;
