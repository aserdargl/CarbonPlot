//! Errors at the independent core's service boundaries.
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    UnknownUnit(String),
    IncompatibleDimension(String),
    InvalidAffine,
    InvalidWorkerCount(usize),
    PoolBuild(String),
    Distribution(String),
    Coordinates(String),
    Analysis(String),
    Axes(String),
    MainPlot(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::Distribution(message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownUnit(unit) => write!(f, "Unknown temperature unit: {unit}"),
            Self::IncompatibleDimension(unit) => write!(f, "Unit is not a temperature: {unit}"),
            Self::InvalidAffine => f.write_str(
                "Kelvin affine scale must be finite and positive; offset must be finite",
            ),
            Self::InvalidWorkerCount(count) => {
                write!(f, "Worker count must be between 1 and 8, got {count}")
            }
            Self::PoolBuild(message)
            | Self::Distribution(message)
            | Self::Coordinates(message)
            | Self::Analysis(message)
            | Self::Axes(message)
            | Self::MainPlot(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}
