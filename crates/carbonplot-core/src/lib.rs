#![forbid(unsafe_code)]

pub mod analysis;
pub mod axes;
pub mod bars;
pub mod coordinates;
pub mod distribution;
pub mod error;
pub mod executor;
pub mod export;
pub mod fit_overlay;
pub mod inspection;
pub mod labels;
pub mod legend_layout;
pub mod main_plot;
pub mod markers;
pub mod navigation;
pub mod numeric;
pub mod paint;
pub mod picking;
pub mod scene3d;
pub mod science;
pub use scene3d::gpu3d;
pub mod isosurface;
pub mod layout;
pub mod library;
pub mod presentation;
pub mod render_jobs;
#[cfg(feature = "unit-catalog")]
#[rustfmt::skip]
mod unit_catalog;
pub mod uncertainty;
pub mod units;
mod view_transform;
pub use view_transform::{VIEW_TRANSFORM_MODES, VIEW_TRANSFORM_PLOT_TYPES};
pub mod workbook;

pub use error::{Error, Result};

mod matrix_axis;
#[cfg(test)]
mod test_units;
