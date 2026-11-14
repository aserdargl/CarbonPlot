use pyo3::prelude::*;
#[pyfunction]
pub fn carbon_plot_heatmap_pick_cells(
    plot: [f64; 4],
    shape: [usize; 2],
    position: [f64; 2],
) -> Vec<(usize, usize)> {
    carbonplot_core::paint::carbon_plot_heatmap_pick_cells(plot, shape, position)
}
#[pyfunction]
pub fn carbon_plot_heatmap_colors(
    py: Python<'_>,
    cells: Vec<Vec<Option<f64>>>,
    stops: Vec<[u8; 3]>,
    limits: [f64; 2],
    logarithmic: bool,
) -> (Vec<Vec<Option<u32>>>, [f64; 2]) {
    py.detach(|| carbonplot_core::paint::heatmap_colors(&cells, &stops, limits, logarithmic))
}
