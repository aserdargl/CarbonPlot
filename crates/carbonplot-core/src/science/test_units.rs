//! Test host only; the production library ships no temperature catalog.
use crate::units::{KelvinAffine, UnitResolver};
use crate::{Error, Result};
pub struct ScienceTestUnits;
impl UnitResolver for ScienceTestUnits {
    fn temperature_affine(&self, unit: &str) -> Result<KelvinAffine> {
        let (scale, offset) = match unit {
            "" | "K" => (1.0, 0.0),
            "mK" => (0.001, 0.0),
            "°C" => (1.0, 273.15),
            "°F" => {
                let offset = 273.15 - 32.0 * (5.0 / 9.0);
                ((5.0 / 9.0 + offset) - offset, offset)
            }
            _ => return Err(Error::UnknownUnit(unit.into())),
        };
        KelvinAffine::new(scale, offset)
    }
}
