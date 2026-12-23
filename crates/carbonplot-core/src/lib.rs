//! Core Rust library for scientific plotting in CarbonPlot.
//!
//! Given measurements and a chart configuration, `carbonplot-core` prepares
//! axes, series geometry, statistical overlays, and retained state for point
//! inspection, panning, zooming, and multi-panel views, without Python or Qt.
//!
//! The supported public API consists of [`analysis`], [`axes`], [`error`],
//! [`export`], [`field`], [`layout`], [`main_plot`], [`scene3d`], [`science`], [`units`],
//! and [`workbook`]. Every other public module is an implementation detail
//! shared with the `carbonplot-py` bindings and may change without notice.
//!
//! ```no_run
//! use carbonplot_core::scene3d::Scene3D;
//! fn main() -> Result<(), carbonplot_core::Error> {
//!     let _surface = Scene3D::from_json(r#"{"mode":"surface","matrix":[[0,1,2],[1,2,1],[2,1,0]]}"#)?;
//!     println!("Created a 3 by 3 surface");
//!     Ok(())
//! }
//! ```
#![forbid(unsafe_code)]

pub mod analysis;
pub mod axes;
#[doc(hidden)]
pub mod bars;
#[doc(hidden)]
pub mod coordinates;
#[doc(hidden)]
pub mod distribution;
pub mod error;
#[doc(hidden)]
pub mod executor;
pub mod export;
pub mod field;
#[doc(hidden)]
pub mod fit_overlay;
#[doc(hidden)]
pub mod inspection;
#[doc(hidden)]
pub mod labels;
#[doc(hidden)]
pub mod legend_layout;
pub mod main_plot;
#[doc(hidden)]
pub mod markers;
#[doc(hidden)]
pub mod navigation;
#[doc(hidden)]
pub mod numeric;
#[doc(hidden)]
pub mod paint;
#[doc(hidden)]
pub mod picking;
pub mod scene3d;
pub mod science;
#[doc(hidden)]
pub use scene3d::gpu3d;
#[doc(hidden)]
pub mod isosurface;
pub mod layout;
#[doc(hidden)]
pub mod library;
#[doc(hidden)]
pub mod presentation;
#[doc(hidden)]
pub mod render_jobs;
#[cfg(feature = "unit-catalog")]
#[rustfmt::skip]
mod unit_catalog;
#[doc(hidden)]
pub mod uncertainty;
pub mod units;
mod view_transform;
pub use view_transform::{VIEW_TRANSFORM_MODES, VIEW_TRANSFORM_PLOT_TYPES};
pub mod workbook;

pub use error::{Error, Result};

mod matrix_axis;
#[cfg(test)]
mod test_units;
