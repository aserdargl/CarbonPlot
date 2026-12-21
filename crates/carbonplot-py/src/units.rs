use carbonplot_core::{
    units::{KelvinAffine, UnitResolver},
    Error, Result,
};
pub(crate) struct AdapterUnits;
impl UnitResolver for AdapterUnits {
    fn temperature_affine(&self, unit: &str) -> Result<KelvinAffine> {
        let (scale, offset) =
            carbonplot_core::units::catalog_affine(unit).map_err(Error::Analysis)?;
        KelvinAffine::new(scale, offset)
    }
}
