use pyo3::prelude::*;

#[pyclass(name = "_CarbonPlotScreenHitIndex", frozen)]
pub(super) struct ScreenHitIndex(carbonplot_core::picking::ScreenHitIndex);

#[pymethods]
impl ScreenHitIndex {
    #[new]
    fn new(
        py: Python<'_>,
        points: Vec<(usize, [f64; 2])>,
        rectangles: Vec<(usize, [f64; 4])>,
    ) -> Self {
        Self(py.detach(|| carbonplot_core::picking::ScreenHitIndex::new(points, rectangles)))
    }

    fn pick(&self, position: [f64; 2], radius: f64) -> Option<usize> {
        self.0.pick(position, radius)
    }
}
