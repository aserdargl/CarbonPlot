#![forbid(unsafe_code)]

pub mod analysis;
pub mod axes;
pub mod coordinates;
pub mod distribution;
pub mod error;
pub mod executor;
pub mod labels;
pub mod main_plot;
pub mod navigation;
pub mod numeric;
pub mod paint;
pub mod picking;
pub mod scene3d;
pub mod science;
pub use scene3d::gpu3d;
pub mod isosurface;
pub mod layout;
pub mod presentation;
pub mod units;
mod view_transform;
pub mod workbook;

pub use error::{Error, Result};

mod matrix_axis;
#[cfg(test)]
mod test_units;
