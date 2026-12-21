//! Host-provided temperature conversions or the optional embedded catalog.
#[cfg(feature = "unit-catalog")]
#[derive(Debug, Default, Clone, Copy)]
pub struct CatalogUnits;

/// Original worksheet diagnostics for transport adapters.
#[cfg(feature = "unit-catalog")]
pub fn catalog_affine(unit: &str) -> Result<(f64, f64)> {
    crate::unit_catalog::temperature_unit_kelvin_affine(unit).map_err(Error::Units)
}

#[cfg(feature = "unit-catalog")]
impl UnitResolver for CatalogUnits {
    fn temperature_affine(&self, unit: &str) -> Result<KelvinAffine> {
        let (scale, offset) = catalog_affine(unit).map_err(|_| {
            if crate::unit_catalog::Unit::parse(unit.trim()).is_ok() {
                Error::IncompatibleDimension(unit.into())
            } else {
                Error::UnknownUnit(unit.into())
            }
        })?;
        KelvinAffine::new(scale, offset)
    }
}

#[cfg(all(test, feature = "unit-catalog"))]
#[test]
fn catalog_temperature() {
    let resolve = |u| CatalogUnits.temperature_affine(u);
    assert!((resolve("degF").unwrap().to_kelvin(32.) - 273.15).abs() < 1e-10);
    assert!(matches!(resolve("m"), Err(Error::IncompatibleDimension(_))));
    assert!(matches!(resolve("unknown"), Err(Error::UnknownUnit(_))));
}
use crate::{Error, Result};

/// A validated transform: kelvin = value * scale + offset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KelvinAffine {
    scale: f64,
    offset: f64,
}

impl KelvinAffine {
    pub fn new(scale: f64, offset: f64) -> Result<Self> {
        if !scale.is_finite() || scale <= 0.0 || !offset.is_finite() {
            return Err(Error::InvalidAffine);
        }
        Ok(Self { scale, offset })
    }

    pub fn scale(self) -> f64 {
        self.scale
    }

    pub fn offset(self) -> f64 {
        self.offset
    }

    pub fn to_kelvin(self, value: f64) -> f64 {
        value * self.scale + self.offset
    }
}

pub trait UnitResolver: Send + Sync {
    /// Resolve temperature aliases and validate the dimension before returning.
    /// Unknown units must return UnknownUnit; other dimensions IncompatibleDimension.
    /// Never assume Kelvin for an invalid unit.
    fn temperature_affine(&self, unit: &str) -> Result<KelvinAffine>;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeResolver;
    impl UnitResolver for FakeResolver {
        fn temperature_affine(&self, unit: &str) -> Result<KelvinAffine> {
            match unit {
                "fake" | "fake-alias" => KelvinAffine::new(2.0, 10.0),
                "length" => Err(Error::IncompatibleDimension(unit.into())),
                _ => Err(Error::UnknownUnit(unit.into())),
            }
        }
    }

    #[test]
    fn aliases_dimension_and_affine_are_host_owned() {
        let resolver: &dyn UnitResolver = &FakeResolver;
        let affine = resolver.temperature_affine("fake").unwrap();
        assert_eq!(affine, resolver.temperature_affine("fake-alias").unwrap());
        assert_eq!(affine.to_kelvin(3.0).to_bits(), 16.0f64.to_bits());
        assert_eq!((affine.scale(), affine.offset()), (2.0, 10.0));
        assert!(matches!(
            resolver.temperature_affine("length"),
            Err(Error::IncompatibleDimension(_))
        ));
        for unit in ["", " ", "unknown"] {
            assert!(matches!(
                resolver.temperature_affine(unit),
                Err(Error::UnknownUnit(_))
            ));
        }
    }

    #[test]
    fn invalid_affine_is_explicit() {
        for scale in [0.0, -0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(KelvinAffine::new(scale, 0.0), Err(Error::InvalidAffine));
        }
        for offset in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(KelvinAffine::new(1.0, offset), Err(Error::InvalidAffine));
        }
    }
}
