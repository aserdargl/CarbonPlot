//! Errors at the independent core's service boundaries.
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputCode {
    Empty,
    LengthMismatch,
    NonFinite,
    InvalidSpan,
    Singular,
    Overflow,
    /// A sample has no position on the axis scale, such as zero on a log axis.
    OutsideScale,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Input {
        code: InputCode,
        series: String,
        axis: Option<Axis>,
        index: Option<usize>,
    },
    UnknownUnit(String),
    IncompatibleDimension(String),
    InvalidAffine,
    InvalidWorkerCount(usize),
    WorkerLimit {
        workers: usize,
        limit: usize,
    },
    PoolBuild(String),
    Distribution(String),
    Coordinates(String),
    Analysis(String),
    Axes(String),
    MainPlot(String),
    Scene3D(String),
    Units(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input {
                code,
                series,
                axis,
                index,
            } => {
                write!(f, "Series {series:?} {code:?}")?;
                if let Some(a) = axis {
                    write!(f, " on {a:?}")?;
                }
                if let Some(i) = index {
                    write!(f, " at index {i}")?;
                }
                Ok(())
            }
            Self::UnknownUnit(unit) => write!(f, "Unknown temperature unit: {unit}"),
            Self::IncompatibleDimension(unit) => write!(f, "Unit is not a temperature: {unit}"),
            Self::InvalidAffine => f.write_str(
                "Kelvin affine scale must be finite and positive; offset must be finite",
            ),
            Self::WorkerLimit { workers, limit } => {
                write!(f, "Requested {workers} workers, expected 1..={limit}")
            }
            Self::InvalidWorkerCount(count) => {
                write!(f, "Worker count must be between 1 and 8, got {count}")
            }
            Self::PoolBuild(message)
            | Self::Distribution(message)
            | Self::Coordinates(message)
            | Self::Analysis(message)
            | Self::Axes(message)
            | Self::MainPlot(message)
            | Self::Scene3D(message)
            | Self::Units(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}
