#![forbid(unsafe_code)]

pub mod distribution;
pub mod error;
pub mod executor;
pub mod numeric;
pub mod units;

pub use error::{Error, Result};
