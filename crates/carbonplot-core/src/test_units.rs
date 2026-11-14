//! Test-only host; no catalog is shipped by the core library.
use crate::units::{KelvinAffine, UnitResolver};
use crate::{Error, Result};

pub struct TestUnits;
impl UnitResolver for TestUnits {
    fn temperature_affine(&self, label: &str) -> Result<KelvinAffine> {
        let (scale, offset) = match label.trim().to_lowercase().as_str() {
            "" | "k" | "kelvin" => (1.0, 0.0),
            "°c" | "degc" | "celsius" | "℃" => (1.0, 273.15),
            "°f" | "degf" | "fahrenheit" | "℉" => {
                let offset = 273.15 - 32.0 * (5.0 / 9.0);
                // The source obtains slope as to_base(1) - to_base(0).
                ((5.0 / 9.0 + offset) - offset, offset)
            }
            _ => return Err(Error::UnknownUnit(label.into())),
        };
        KelvinAffine::new(scale, offset)
    }
}
