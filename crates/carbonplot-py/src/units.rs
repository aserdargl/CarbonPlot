use carbonplot_core::{
    units::{KelvinAffine, UnitResolver},
    Error, Result,
};
pub(crate) struct AdapterUnits;
impl UnitResolver for AdapterUnits {
    fn temperature_affine(&self, unit: &str) -> Result<KelvinAffine> {
        let (scale, offset) =
            crate::unit_catalog::temperature_unit_kelvin_affine(unit).map_err(Error::from)?;
        KelvinAffine::new(scale, offset)
    }
}
