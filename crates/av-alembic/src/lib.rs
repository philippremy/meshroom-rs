//! Alembic archives, in Rust, without Alembic: the Ogawa file layer and a model of its objects
//! and properties, plus the few schemas AliceVision writes.
//!
//! Only Ogawa archives are read and written (HDF5 ones, which Alembic can still open, are not),
//! and wide strings are not supported.

mod error;
mod model;
mod murmur;
mod ogawa;
mod read;
mod schema;
mod values;
mod write;

pub use error::{Error, Result};
pub use model::*;
pub use read::{read, read_bytes};
pub use schema::*;
pub use write::{write, write_bytes, write_to};
