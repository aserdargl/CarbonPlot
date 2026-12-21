use carbonplot_core::paint::{
    clip_capture::{self, ClipCapture, ClipElements},
    dash_pattern,
    hairline::RasterImage,
    main_line_policy::{minimum_points, MainLinePolicy},
    mapped,
    polyline_dash::{self, DenseDash},
    polyline_outline::{Cap, Join, Stroke},
    projection::{self, ProjectedRun, SeriesProjection},
    raster_colors, raster_view, strip_plan, wide_stroke,
};
use numpy::{
    ndarray::Array2, IntoPyArray, PyArray1, PyArray2, PyArrayMethods, PyReadonlyArray1,
    PyReadonlyArray2, PyReadwriteArray1, PyReadwriteArray2, PyUntypedArrayMethods,
};
use pyo3::exceptions::{PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyFloat, PyInt, PyList, PySequence, PyTuple};

#[pyfunction]
pub fn _carbon_plot_strip_schedule<'py>(
    py: Python<'py>,
    ordered: usize,
    series: usize,
    width: i32,
    device_bytes: usize,
    full_format_supported: bool,
    plot: [f64; 2],
    margin: f64,
    scale: f64,
) -> Option<(
    bool,
    Bound<'py, PyArray1<f64>>,
    Bound<'py, PyArray1<f64>>,
    Vec<[i32; 4]>,
)> {
    let plan = strip_plan::schedule(
        ordered,
        series,
        width,
        device_bytes,
        full_format_supported,
        plot,
        margin,
        scale,
    )?;
    Some((
        plan.full_device,
        plan.lefts.into_pyarray(py),
        plan.rights.into_pyarray(py),
        plan.backings,
    ))
}

#[pyfunction]
pub fn _carbon_plot_share_strip_projection(
    full_device: bool,
    visits: usize,
    points: usize,
    antialias: bool,
    pens: Vec<(bool, f64)>,
    scale: f64,
) -> Option<bool> {
    strip_plan::share_projection(full_device, visits, points, antialias, &pens, scale)
}

#[pyfunction]
pub fn _carbon_plot_strip_workers(
    exporting: bool,
    scale: f64,
    full_device: bool,
    tasks: usize,
) -> usize {
    strip_plan::worker_limit(exporting, scale, full_device, tasks)
}

#[pyfunction(signature = (color, dashed, width, cosmetic, has_mask, dash_alpha_override=None))]
pub fn _carbon_plot_raster_stroke_colors(
    color: [u16; 4],
    dashed: bool,
    width: f64,
    cosmetic: bool,
    has_mask: bool,
    dash_alpha_override: Option<u16>,
) -> (u32, u32, u32) {
    raster_colors::stroke_colors(
        color,
        dashed,
        width,
        cosmetic,
        has_mask,
        dash_alpha_override,
    )
}

#[pyfunction]
pub fn _carbon_plot_raster_stop_colors(
    stops: Vec<(f64, [u16; 4])>,
) -> Vec<(f64, (u16, u16, u16, u16))> {
    stops
        .into_iter()
        .map(|(position, rgba)| {
            let [r, g, b, a] = raster_colors::premultiply(rgba);
            (position, (r, g, b, a))
        })
        .collect()
}

#[pyfunction]
pub fn _carbon_plot_raster_argb(color: [u16; 4]) -> u32 {
    raster_colors::premultiplied_argb(color)
}

#[pyfunction(signature = (surface, corners, coverage_padding))]
pub fn _carbon_plot_raster_clip_bounds(
    surface: [i32; 4],
    corners: [f64; 4],
    coverage_padding: Option<i32>,
) -> Option<[i32; 4]> {
    raster_view::clip_bounds(surface, corners, coverage_padding)
}

#[pyfunction]
pub fn _carbon_plot_wide_pens_eligible(
    pens: Vec<(u8, bool, bool, f64, bool)>,
    scale: f64,
    allow_dashes: bool,
) -> bool {
    pens.into_iter()
        .all(|(style, outline, brush, width, cosmetic)| {
            raster_view::wide_pen_eligible(
                style,
                outline,
                brush,
                width,
                cosmetic,
                scale,
                allow_dashes,
            )
        })
}

#[pyclass(name = "_CarbonPlotProjectedRun", module = "carbonplot_native")]
#[derive(Default)]
pub struct RasterProjectedRun(ProjectedRun);

#[pymethods]
impl RasterProjectedRun {
    #[new]
    fn new() -> Self {
        Self::default()
    }

    fn append(&mut self, py: Python<'_>, points: Vec<[f64; 2]>) -> bool {
        py.detach(|| self.0.append(points))
    }

    fn finish<'py>(&mut self, py: Python<'py>, close: bool) -> Bound<'py, PyArray1<f64>> {
        self.0.finish(close).into_pyarray(py)
    }
}

#[pyfunction]
pub fn _carbon_plot_decode_linear_runs<'py>(
    py: Python<'py>,
    data: &[u8],
) -> Option<Vec<Bound<'py, PyArray2<f64>>>> {
    let runs = py.detach(|| carbonplot_qt_codec::decode_linear_runs(data))?;
    Some(line_runs_to_python(py, runs))
}

#[pyfunction]
pub fn _carbon_plot_decode_qt_replay_runs<'py>(
    py: Python<'py>,
    data: &[u8],
) -> Option<Vec<Bound<'py, PyArray2<f64>>>> {
    let runs = py.detach(|| carbonplot_qt_codec::decode_qt_replay_runs(data))?;
    Some(line_runs_to_python(py, runs))
}

fn line_runs_to_python(py: Python<'_>, runs: Vec<Vec<f64>>) -> Vec<Bound<'_, PyArray2<f64>>> {
    runs.into_iter()
        .map(|run| {
            Array2::from_shape_vec((run.len() / 2, 2), run)
                .expect("interleaved line coordinates")
                .into_pyarray(py)
        })
        .collect()
}

#[pyfunction]
pub fn _carbon_plot_encode_linear_contour<'py>(
    py: Python<'py>,
    points: PyReadonlyArray2<'_, f64>,
) -> Option<Bound<'py, PyBytes>> {
    if points.shape()[1] != 2 || !points.is_aligned() {
        return None;
    }
    let bytes = if points.is_c_contiguous() {
        let (points, _) = points.as_slice().ok()?.as_chunks();
        py.detach(|| carbonplot_qt_codec::encode_linear_contour(points))
    } else {
        let rows: Vec<_> = points
            .as_array()
            .rows()
            .into_iter()
            .map(|row| [row[0], row[1]])
            .collect();
        py.detach(|| carbonplot_qt_codec::encode_linear_contour(&rows))
    };
    Some(PyBytes::new(py, &bytes))
}

#[pyfunction(signature = (style, has_override))]
pub fn _carbon_plot_pen_dash_defaults(style: Option<i64>, has_override: bool) -> Option<[f64; 2]> {
    dash_pattern::pen_dash_defaults(style, has_override)
}

#[pyfunction(signature = (style, saved, colors, scale))]
pub fn _carbon_plot_dash_pattern(
    py: Python<'_>,
    style: &Bound<'_, PyAny>,
    saved: Option<&Bound<'_, PyAny>>,
    colors: usize,
    scale: f64,
) -> PyResult<Option<([f64; 2], Vec<f64>)>> {
    let style = match py.get_type::<PyInt>().call1((style,)) {
        Ok(style) => style.extract::<i64>().ok(),
        Err(error)
            if error.is_instance_of::<PyTypeError>(py)
                || error.is_instance_of::<PyValueError>(py) =>
        {
            None
        }
        Err(error) => return Err(error),
    };
    let saved = saved
        .map(|value| -> PyResult<_> {
            let values = if let Ok(mapping) = value.cast::<PyDict>() {
                [mapping.get_item("length")?, mapping.get_item("gap")?]
            } else if (value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>())
                && value.len()? >= 2
            {
                [Some(value.get_item(0)?), Some(value.get_item(1)?)]
            } else {
                [None, None]
            };
            let mut numbers = [None; 2];
            for (number, value) in numbers.iter_mut().zip(values) {
                if let Some(value) = value {
                    match py.get_type::<PyFloat>().call1((value,)) {
                        Ok(value) => {
                            let value: f64 = value.extract()?;
                            if value.is_infinite() {
                                return Err(PyOverflowError::new_err(
                                    "cannot convert float infinity to integer",
                                ));
                            }
                            *number = Some(value);
                        }
                        Err(error)
                            if error.is_instance_of::<PyTypeError>(py)
                                || error.is_instance_of::<PyValueError>(py) => {}
                        Err(error) => return Err(error),
                    }
                }
            }
            Ok(numbers)
        })
        .transpose()?;
    Ok(dash_pattern::plan(style, saved, colors, scale))
}

#[pyclass(
    frozen,
    name = "_CarbonPlotMainLinePolicy",
    module = "carbonplot_native"
)]
pub struct RasterLinePolicy {
    core: MainLinePolicy,
}

#[pymethods]
impl RasterLinePolicy {
    #[new]
    fn new(counts: Vec<usize>, exporting: bool, raster: bool) -> Self {
        Self {
            core: MainLinePolicy::new(counts, exporting, raster),
        }
    }

    #[staticmethod]
    fn minimum_points(exporting: bool) -> usize {
        minimum_points(exporting)
    }

    fn dense_batch(&self, paths: Vec<(usize, String)>) -> bool {
        self.core.dense_batch(&paths)
    }

    fn clip_margin(
        &self,
        role: &str,
        solid: bool,
        colors: usize,
        width: f64,
        miter_limit: f64,
    ) -> Option<f64> {
        self.core
            .clip_margin(role, solid, colors, width, miter_limit)
    }

    fn native_dash(
        &self,
        series: usize,
        role: &str,
        image: bool,
        cosmetic: bool,
        device_width: f64,
        has_dash: bool,
    ) -> bool {
        self.core
            .native_dash(series, role, image, cosmetic, device_width, has_dash)
    }
}

#[pyfunction]
pub fn _carbon_plot_project_line(
    py: Python<'_>,
    x: PyReadonlyArray1<'_, f64>,
    y: PyReadonlyArray1<'_, f64>,
    mut points: PyReadwriteArray2<'_, f64>,
    domain: [f64; 4],
    plot: [f64; 4],
    allow_coincident: bool,
) -> PyResult<bool> {
    let x = x.as_slice()?;
    let y = y.as_slice()?;
    if points.shape() != [x.len(), 2] {
        return Ok(false);
    }
    let (points, _) = points.as_slice_mut()?.as_chunks_mut();
    Ok(py.detach(|| projection::project_line(x, y, points, domain, plot, allow_coincident)))
}

#[pyclass(name = "_CarbonPlotSeriesProjection", module = "carbonplot_native")]
pub struct RasterSeriesProjection {
    x: Py<PyArray1<f64>>,
    y: Py<PyArray1<f64>>,
    points: Option<Py<PyArray2<f64>>>,
    core: SeriesProjection,
}

#[pymethods]
impl RasterSeriesProjection {
    #[new]
    fn new(x: Py<PyArray1<f64>>, y: Py<PyArray1<f64>>) -> Self {
        Self {
            x,
            y,
            points: None,
            core: SeriesProjection::default(),
        }
    }

    fn project<'py>(
        &mut self,
        py: Python<'py>,
        domain: [f64; 4],
        plot: [f64; 4],
    ) -> PyResult<Option<Bound<'py, PyArray2<f64>>>> {
        let x = self.x.bind(py).try_readonly()?;
        let y = self.y.bind(py).try_readonly()?;
        let x = x.as_slice()?;
        let y = y.as_slice()?;
        let array = self
            .points
            .get_or_insert_with(|| PyArray2::zeros(py, [x.len(), 2], false).unbind())
            .bind(py);
        let mut points = array.try_readwrite()?;
        let (points, _) = points.as_slice_mut()?.as_chunks_mut();
        let valid = py.detach(|| self.core.project(x, y, points, domain, plot));
        Ok(valid.then(|| array.clone()))
    }
}

#[pyfunction(signature = (x, breaks, blocks, lefts, rights, margin, domain, plot))]
pub fn _carbon_plot_strip_plan(
    py: Python<'_>,
    x: PyReadonlyArray1<'_, f64>,
    breaks: PyReadonlyArray1<'_, isize>,
    blocks: Option<(
        PyReadonlyArray1<'_, f64>,
        PyReadonlyArray1<'_, f64>,
        [f64; 2],
    )>,
    lefts: PyReadonlyArray1<'_, f64>,
    rights: PyReadonlyArray1<'_, f64>,
    margin: f64,
    domain: [f64; 4],
    plot: [f64; 4],
) -> PyResult<Option<(Vec<Vec<(usize, usize)>>, usize)>> {
    let x = x.as_slice()?;
    let breaks = breaks.as_slice()?;
    let lefts = lefts.as_slice()?;
    let rights = rights.as_slice()?;
    let blocks = blocks
        .as_ref()
        .map(|(low, high, y)| -> PyResult<_> { Ok((low.as_slice()?, high.as_slice()?, *y)) })
        .transpose()?;
    let view = strip_plan::View { domain, plot };
    Ok(py.detach(|| strip_plan::strips(x, breaks, blocks, lefts, rights, margin, view)))
}

#[pyfunction]
pub fn _carbon_plot_viewport_parts(
    py: Python<'_>,
    x: PyReadonlyArray1<'_, f64>,
    breaks: PyReadonlyArray1<'_, isize>,
    backwards_run: bool,
    margin: f64,
    domain: [f64; 4],
    plot: [f64; 4],
) -> PyResult<Option<Vec<(usize, usize)>>> {
    let x = x.as_slice()?;
    let breaks = breaks.as_slice()?;
    let view = strip_plan::View { domain, plot };
    Ok(py.detach(|| strip_plan::viewport_parts(x, breaks, backwards_run, margin, view)))
}

#[pyclass(
    name = "_CarbonPlotContourPalette",
    frozen,
    module = "carbonplot_native"
)]
pub struct ContourPalette(carbonplot_core::paint::contour::ContourPalette);

#[pymethods]
impl ContourPalette {
    #[new]
    fn new(stops: Vec<[u8; 3]>) -> Self {
        Self(carbonplot_core::paint::contour::ContourPalette::new(stops))
    }

    fn band_colors(&self, count: usize) -> Vec<[u8; 4]> {
        self.0.band_colors(count)
    }

    fn contrast(&self, position: f64) -> (bool, bool) {
        self.0.contrast(position)
    }

    fn light_grid(&self) -> bool {
        self.0.light_grid()
    }

    fn knot_color(&self, value: f64, low: f64, high: f64) -> [u8; 3] {
        self.0.knot_color(value, low, high)
    }
}

#[pyclass(name = "_CarbonPlotContourLabelLayout", module = "carbonplot_native")]
pub struct ContourLabelLayout(carbonplot_core::labels::ContourLabelLayout);

#[pymethods]
impl ContourLabelLayout {
    #[new]
    fn new(plot: [f64; 4]) -> Self {
        Self(carbonplot_core::labels::ContourLabelLayout::new(plot))
    }

    fn place(&mut self, anchor: [f64; 2], text_width: f64) -> Option<[f64; 4]> {
        self.0.place(anchor, text_width)
    }
}

#[pyclass(frozen, module = "carbonplot_native")]
pub struct ContourFrame {
    core: carbonplot_core::paint::contour::ContourFrame,
}

type ContourDecorationResult = (
    [Vec<f64>; 2],
    [Vec<(usize, f64)>; 2],
    [f64; 4],
    Vec<[f64; 4]>,
    Vec<(usize, f64)>,
);

type ContourHitSources<'py> = (
    [Bound<'py, PySequence>; 2],
    [f64; 2],
    PyRef<'py, ContourPalette>,
);
type ContourKnotRecord = (usize, usize, [f64; 2], Option<(f64, f64, [u8; 3])>);

fn matrix_cell<'py>(
    table: &Bound<'py, PySequence>,
    row: usize,
    column: usize,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    if row >= table.len()? {
        return Ok(None);
    }
    let row = table.get_item(row)?.cast_into::<PySequence>()?;
    if column >= row.len()? {
        return Ok(None);
    }
    row.get_item(column).map(Some)
}

fn matrix_number(value: Option<Bound<'_, PyAny>>) -> PyResult<Option<f64>> {
    value
        .filter(|value| value.is_instance_of::<PyInt>() || value.is_instance_of::<PyFloat>())
        .map(|value| value.extract::<f64>())
        .transpose()
}

impl ContourFrame {
    pub(crate) fn new(plot: [f64; 4], extent: [[f64; 2]; 2], reversed: [bool; 2]) -> Self {
        Self {
            core: carbonplot_core::paint::contour::ContourFrame::new(plot, extent, reversed),
        }
    }
}

#[pymethods]
impl ContourFrame {
    fn target(&self) -> [[f64; 2]; 2] {
        self.core.target()
    }

    fn centers(&self, x: Vec<f64>, y: Vec<f64>) -> (Vec<f64>, Vec<f64>) {
        self.core.centers(&x, &y)
    }

    fn decorations(
        &self,
        centers: [Vec<f64>; 2],
        counts: [usize; 2],
        levels: usize,
        edge_count: usize,
    ) -> ContourDecorationResult {
        let plan = self
            .core
            .decorations([&centers[0], &centers[1]], counts, levels, edge_count);
        (plan.grid, plan.ticks, plan.colorbar, plan.bands, plan.edges)
    }

    #[pyo3(signature = (centers, counts, sources=None))]
    fn knots(
        &self,
        centers: [Vec<f64>; 2],
        counts: [usize; 2],
        sources: Option<ContourHitSources<'_>>,
    ) -> PyResult<Option<(bool, Vec<ContourKnotRecord>)>> {
        let Some((show, knots)) =
            self.core
                .knots([&centers[0], &centers[1]], counts, sources.is_some())
        else {
            return Ok(None);
        };
        let mut records = Vec::with_capacity(knots.len());
        for (row, column, point) in knots {
            let hit = if let Some(([values, raw], [low, high], palette)) = &sources {
                let value = matrix_cell(values, row, column)?
                    .map(|value| value.extract::<f64>())
                    .transpose()?
                    .unwrap_or(0.);
                let raw = matrix_number(matrix_cell(raw, row, column)?)?.unwrap_or(value);
                Some((value, raw, palette.0.knot_color(value, *low, *high)))
            } else {
                None
            };
            records.push((row, column, point, hit));
        }
        Ok(Some((show, records)))
    }

    fn project(&self, points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
        points
            .into_iter()
            .map(|point| self.core.project(point))
            .collect()
    }

    fn polyline_paths<'py>(
        &self,
        py: Python<'py>,
        polylines: Vec<Vec<[f64; 2]>>,
    ) -> Vec<Option<Bound<'py, PyBytes>>> {
        let paths: Vec<_> = py.detach(|| {
            polylines
                .iter()
                .map(|samples| {
                    self.core
                        .polyline(samples)
                        .map(|vertices| carbonplot_qt_codec::encode_linear_contour(&vertices))
                })
                .collect()
        });
        paths
            .into_iter()
            .map(|path| path.map(|path| PyBytes::new(py, &path)))
            .collect()
    }

    fn band_pixels<'py>(
        &self,
        py: Python<'py>,
        shape: [usize; 2],
        bands: Vec<i64>,
        palette: Vec<[u8; 4]>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let pixels = py
            .detach(|| self.core.band_pixels(shape, &bands, &palette))
            .ok_or_else(|| crate::value_error("Invalid contour raster size or palette"))?;
        Ok(PyBytes::new(py, &pixels))
    }
}

#[pyfunction(signature = (pixels, extent, clip, runs, round, scale, offset, argb, pen=None, tile=None, dash=None, options=None, mask=None))]
pub fn _carbon_plot_raster_stroked_polyline(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    clip: [i32; 4],
    runs: Vec<PyReadonlyArray1<'_, f64>>,
    round: [bool; 2],
    scale: f64,
    offset: f64,
    argb: u32,
    pen: Option<(u8, u8, f64, f64)>,
    tile: Option<[i32; 2]>,
    dash: Option<(Vec<f64>, f64)>,
    options: Option<(bool, bool, u32, u32)>,
    mask: Option<PyReadonlyArray1<'_, u8>>,
) -> PyResult<bool> {
    let (force_open, cosmetic, half_argb, cosmetic_argb) =
        options.unwrap_or((false, false, argb, argb));
    let mut color = argb.to_le_bytes();
    if color[..3].iter().any(|&channel| channel > color[3]) {
        return Ok(false);
    }
    let (cap, join, width, miter_limit) = pen.unwrap_or((
        if round[0] { 2 } else { 1 },
        if round[1] { 1 } else { 0 },
        2.,
        2.,
    ));
    let cap = match cap {
        0 => Cap::Flat,
        1 => Cap::Square,
        2 => Cap::Round,
        _ => return Ok(false),
    };
    let join = match join {
        0 => Join::Bevel,
        1 => Join::Round,
        2 => Join::Miter,
        3 => Join::SvgMiter,
        _ => return Ok(false),
    };
    if !(width.is_finite() && width >= 0. && scale.is_finite() && scale > 0. && offset.is_finite())
    {
        return Ok(false);
    }
    let stroke = Stroke {
        cap,
        join,
        width: if width == 0. { 1. } else { width },
        miter_limit,
    };
    let [backing_x, tile_width] = tile.unwrap_or([0, extent[0]]);
    if !(1..=32768).contains(&extent[0])
        || backing_x < 0
        || !backing_x
            .checked_add(tile_width)
            .is_some_and(|end| end <= extent[0])
        || clip[0] < backing_x
        || clip[2] <= clip[0]
        || clip[2] > backing_x + tile_width
    {
        return Ok(false);
    }
    let local_clip = [clip[0] - backing_x, clip[1], clip[2] - backing_x, clip[3]];
    let Some(mut image) =
        RasterImage::new(pixels.as_slice_mut()?, [tile_width, extent[1]], local_clip)
    else {
        return Ok(false);
    };
    let masked = mask.is_some();
    if let Some(mask) = &mask {
        let Some(clipped) = image.with_mask(mask.as_slice()?) else {
            return Ok(false);
        };
        image = clipped;
    }
    let points = runs
        .iter()
        .map(PyReadonlyArray1::as_slice)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(py.detach(|| {
        let mut dash = dash
            .as_ref()
            .map(|(pattern, phase)| (pattern.as_slice(), *phase));
        if cosmetic && width <= 1. {
            if !masked {
                color = cosmetic_argb.to_le_bytes();
            }
            let opacity = if width == 0. || !masked {
                256
            } else {
                (width * 256.) as u16
            };
            return image
                .draw_cosmetic(
                    &points,
                    [scale, offset],
                    extent,
                    backing_x,
                    !matches!(cap, Cap::Flat),
                    color,
                    opacity,
                    dash,
                )
                .is_some();
        }
        if let Some((pattern, _)) = dash {
            match polyline_dash::dense_dash(
                &points,
                stroke.width,
                pattern,
                extent,
                [scale, offset],
                cosmetic,
            ) {
                DenseDash::Invisible => return true,
                DenseDash::HalfAlpha => {
                    color = half_argb.to_le_bytes();
                    dash = None;
                }
                DenseDash::Normal => {}
            }
        }
        let device_runs;
        let (points, transform) = if cosmetic {
            device_runs = points
                .iter()
                .map(|run| {
                    run.iter()
                        .enumerate()
                        .map(|(i, value)| {
                            if i.is_multiple_of(2) {
                                value * scale + offset
                            } else {
                                value * scale
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            (device_runs.iter().map(Vec::as_slice).collect(), [1., 0.])
        } else {
            (points, [scale, offset])
        };
        let dashed;
        let points = if let Some((pattern, phase)) = dash {
            let Some(segments) =
                polyline_dash::dash_runs(&points, stroke, pattern, phase, extent, transform)
            else {
                return false;
            };
            dashed = segments;
            dashed.iter().map(Vec::as_slice).collect()
        } else {
            points
        };
        let Some(outline) = carbonplot_core::paint::polyline_outline::polyline_outline(
            points,
            stroke,
            force_open && dash.is_none(),
        ) else {
            return false;
        };
        wide_stroke::raster_polyline(
            &mut image, &outline, extent, clip, transform, color, backing_x,
        )
        .is_some()
    }))
}

#[pyfunction]
pub fn _carbon_plot_fill_path(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    scale: f64,
    path: &[u8],
    argb: u32,
    mask: Option<PyReadonlyArray1<'_, u8>>,
) -> PyResult<bool> {
    let color = argb.to_le_bytes();
    if color[..3].iter().any(|&channel| channel > color[3]) {
        return Ok(false);
    }
    let Some(mut image) =
        RasterImage::new(pixels.as_slice_mut()?, extent, [0, 0, extent[0], extent[1]])
    else {
        return Ok(false);
    };
    if let Some(mask) = &mask {
        let Some(clipped) = image.with_mask(mask.as_slice()?) else {
            return Ok(false);
        };
        image = clipped;
    }
    Ok(py.detach(|| wide_stroke::fill_path(&mut image, path, extent, scale, |_| color).is_some()))
}

#[pyfunction]
pub fn _carbon_plot_fill_vertical_gradient(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    scale: f64,
    path: &[u8],
    axis: [f64; 2],
    stops: Vec<(f64, [u16; 4])>,
    mask: Option<PyReadonlyArray1<'_, u8>>,
) -> PyResult<bool> {
    let clip = [0, 0, extent[0], extent[1]];
    let Some(mut image) = RasterImage::new(pixels.as_slice_mut()?, extent, clip) else {
        return Ok(false);
    };
    if let Some(mask) = &mask {
        let Some(clipped) = image.with_mask(mask.as_slice()?) else {
            return Ok(false);
        };
        image = clipped;
    }
    Ok(py.detach(|| {
        let Some(rows) =
            carbonplot_core::paint::gradient::vertical_rows(extent[1], scale, axis, &stops)
        else {
            return false;
        };
        wide_stroke::fill_path(&mut image, path, extent, scale, |y| rows[y as usize]).is_some()
    }))
}

#[pyfunction]
pub fn _carbon_plot_fill_gradient_rect(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    clip: [i32; 4],
    scale: f64,
    rect: [f64; 4],
    axis: [f64; 2],
    stops: Vec<(f64, [u16; 4])>,
    mask: Option<PyReadonlyArray1<'_, u8>>,
) -> PyResult<bool> {
    let Some(mut image) = RasterImage::new(pixels.as_slice_mut()?, extent, clip) else {
        return Ok(false);
    };
    if let Some(mask) = &mask {
        let Some(clipped) = image.with_mask(mask.as_slice()?) else {
            return Ok(false);
        };
        image = clipped;
    }
    Ok(py.detach(|| {
        let Some(rows) =
            carbonplot_core::paint::gradient::vertical_rows(extent[1], scale, axis, &stops)
        else {
            return false;
        };
        image.fill_gradient_rect(rect, &rows).is_some()
    }))
}

type ClipLayerInput = (Option<Vec<[i32; 4]>>, Vec<(u8, [f64; 2])>, bool);

#[pyclass(name = "_CarbonPlotClipCapture", module = "carbonplot_native")]
pub struct PainterClipCapture {
    core: ClipCapture,
}

#[pymethods]
impl PainterClipCapture {
    #[new]
    fn new() -> Self {
        Self {
            core: ClipCapture::new(),
        }
    }

    fn save(&mut self) {
        self.core.save();
    }

    fn restore(&mut self) {
        self.core.restore();
    }

    fn has_layers(&self, rectangles_only: bool) -> bool {
        self.core.has_layers(rectangles_only)
    }

    fn record_rectangle(&mut self, operation: u8, identity: bool, rectangle: [i32; 4]) {
        self.core.record(
            operation,
            identity,
            Some(wide_stroke::ClipLayer::Rectangles(vec![rectangle])),
        );
    }

    fn record_region(&mut self, operation: u8, identity: bool, bytes: &[u8], count: usize) {
        let layer = if count == 0 {
            Some(wide_stroke::ClipLayer::Rectangles(Vec::new()))
        } else {
            clip_capture::region_rectangles(bytes, count)
        };
        self.core.record(operation, identity, layer);
    }

    #[pyo3(signature = (operation, identity, elements, device_bounds, antialias, odd_even))]
    fn record_path(
        &mut self,
        operation: u8,
        identity: bool,
        elements: ClipElements,
        device_bounds: Option<[i32; 4]>,
        antialias: bool,
        odd_even: bool,
    ) {
        self.core.record(
            operation,
            identity,
            clip_capture::path_layer(elements, device_bounds, antialias, odd_even),
        );
    }

    fn mask<'py>(
        &self,
        py: Python<'py>,
        extent: [i32; 2],
        bounds: [i32; 4],
        scale: f64,
    ) -> Option<Bound<'py, PyBytes>> {
        let layers = self.core.layers()?;
        let mask = py.detach(|| wide_stroke::clip_mask(extent, bounds, scale, &layers))?;
        Some(PyBytes::new(py, &mask))
    }
}

#[pyfunction]
pub fn _carbon_plot_clip_mask<'py>(
    py: Python<'py>,
    extent: [i32; 2],
    bounds: [i32; 4],
    scale: f64,
    layers: Vec<ClipLayerInput>,
) -> Option<Bound<'py, pyo3::types::PyBytes>> {
    use wide_stroke::ClipLayer;
    let layers: Vec<_> = layers
        .into_iter()
        .map(|(rectangles, elements, odd_even)| match rectangles {
            Some(rectangles) => ClipLayer::Rectangles(rectangles),
            None => ClipLayer::Path { elements, odd_even },
        })
        .collect();
    let mask = py.detach(|| wide_stroke::clip_mask(extent, bounds, scale, &layers))?;
    Some(pyo3::types::PyBytes::new(py, &mask))
}

#[pyfunction]
pub fn _carbon_plot_raster_outline(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    clip: [i32; 4],
    data: &[u8],
    scale: f64,
    offset: f64,
    argb: u32,
) -> PyResult<bool> {
    let color = argb.to_le_bytes();
    if color[..3].iter().any(|&channel| channel > color[3]) {
        return Ok(false);
    }
    let Some(mut image) = RasterImage::new(pixels.as_slice_mut()?, extent, clip) else {
        return Ok(false);
    };
    Ok(py.detach(|| {
        carbonplot_core::paint::wide_stroke::raster_outline(
            &mut image, data, extent, clip, scale, offset, color,
        )
        .is_some()
    }))
}
#[pyfunction]
pub fn carbon_plot_heatmap_pick_cells(
    plot: [f64; 4],
    shape: [usize; 2],
    position: [f64; 2],
) -> Vec<(usize, usize)> {
    carbonplot_core::paint::carbon_plot_heatmap_pick_cells(plot, shape, position)
}

#[pyclass(frozen, module = "carbonplot_native")]
pub struct HeatmapCellLayout {
    core: carbonplot_core::paint::heatmap::HeatmapCellLayout,
}

#[pyclass(frozen, module = "carbonplot_native")]
pub struct HeatmapRasterPlan {
    core: carbonplot_core::paint::heatmap::HeatmapRasterPlan,
}

#[pymethods]
impl HeatmapCellLayout {
    fn cells(&self) -> (bool, Vec<(usize, f64, f64)>, Vec<(usize, f64, f64)>) {
        (
            self.core.physical,
            self.core.rows.clone(),
            self.core.columns.clone(),
        )
    }

    fn pick(&self, position: [f64; 2]) -> Vec<(usize, usize)> {
        self.core.pick(position)
    }

    fn pick_hit<'py>(
        &self,
        position: [f64; 2],
        hits: Bound<'py, PyAny>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let eager = if hits.is_callable() {
            None
        } else {
            Some(hits.cast::<PySequence>()?)
        };
        for (row, column) in self.core.containing_cells(position) {
            let hit = if let Some(grid) = eager {
                matrix_cell(grid, row, column)?
            } else {
                Some(hits.call1((row, column))?)
            };
            if let Some(hit) = hit.filter(|hit| !hit.is_none()) {
                return Ok(Some(hit));
            }
        }
        Ok(None)
    }

    fn raster_plan(
        &self,
        extent: [i32; 2],
        eager_hits: bool,
        value_labels: bool,
        plain_surface: bool,
    ) -> Option<HeatmapRasterPlan> {
        self.core
            .raster_plan(extent, eager_hits, value_labels, plain_surface)
            .map(|core| HeatmapRasterPlan { core })
    }

    fn labels(
        &self,
        centers: [Vec<f64>; 2],
    ) -> Option<(
        u8,
        bool,
        Vec<carbonplot_core::paint::heatmap::HeatmapAxisLabel>,
        Vec<carbonplot_core::paint::heatmap::HeatmapAxisLabel>,
    )> {
        let plan = self.core.labels([&centers[0], &centers[1]])?;
        Some((plan.font_size, plan.value_fits, plan.rows, plan.columns))
    }

    fn hit(
        &self,
        row: usize,
        column: usize,
        tables: [Bound<'_, PySequence>; 3],
    ) -> PyResult<Option<([usize; 2], [f64; 4], [f64; 2], f64, f64, Option<u32>)>> {
        let Some(geometry) = self.core.hit_geometry(row, column) else {
            return Ok(None);
        };
        let [row, column] = geometry.source;
        let [values, raw, colors] = tables;
        let Some(value) = matrix_number(matrix_cell(&values, row, column)?)? else {
            return Ok(None);
        };
        let raw = matrix_number(matrix_cell(&raw, row, column)?)?.unwrap_or(value);
        let color = matrix_cell(&colors, row, column)?
            .map(|item| item.extract::<Option<u32>>())
            .transpose()?
            .flatten();
        Ok(Some((
            geometry.source,
            geometry.rect,
            geometry.center,
            value,
            raw,
            color,
        )))
    }
}

#[pyfunction]
pub fn _carbon_plot_heatmap_colorbar(
    plot: [f64; 4],
    values: [f64; 2],
    logs: [f64; 2],
    logarithmic: bool,
    stop_count: usize,
    label_width: f64,
) -> Option<([f64; 4], Vec<f64>, [([f64; 4], f64); 3])> {
    let plan = carbonplot_core::paint::heatmap::colorbar(
        plot,
        values,
        logs,
        logarithmic,
        stop_count,
        label_width,
    )?;
    Some((plan.rect, plan.stops, plan.labels))
}

#[pyfunction]
pub fn _carbon_plot_heatmap_value_label(value: f64, rgb: [u8; 3]) -> (String, bool) {
    carbonplot_core::paint::heatmap::value_label(value, rgb)
}

#[pyfunction]
pub fn _carbon_plot_matrix_frame(
    size: [f64; 2],
    widest_row: f64,
    titled: bool,
    contour: bool,
) -> ([f64; 4], [f64; 4], ([f64; 4], [f64; 2], [f64; 4]), [f64; 3]) {
    use carbonplot_core::paint::matrix::{frame, MatrixStyle};
    let style = if contour {
        MatrixStyle::Contour
    } else {
        MatrixStyle::Heatmap
    };
    let plan = frame(size, widest_row, titled, style);
    (
        plan.grid,
        plan.title,
        (plan.x_title, plan.y_origin, plan.y_title),
        [
            plan.row_text_width,
            plan.row_elide_width,
            plan.colorbar_text_width,
        ],
    )
}

#[pyfunction]
pub fn _carbon_plot_heatmap_layout(
    plot: [f64; 4],
    shape: [usize; 2],
    edges: [Vec<f64>; 2],
    numeric: [bool; 2],
    reversed: [bool; 2],
) -> Option<HeatmapCellLayout> {
    carbonplot_core::paint::heatmap::HeatmapCellLayout::new(
        plot,
        shape,
        edges.each_ref().map(Vec::as_slice),
        numeric,
        reversed,
    )
    .map(|core| HeatmapCellLayout { core })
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
#[pyfunction]
pub fn _carbon_plot_raster_hairline(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    clip: [i32; 4],
    points: PyReadonlyArray1<'_, f64>,
    offset: f64,
    square_caps: bool,
    color: [u8; 3],
) -> PyResult<bool> {
    let Some(mut image) = RasterImage::new(pixels.as_slice_mut()?, extent, clip) else {
        return Ok(false);
    };
    let points = points.as_slice()?;
    if points.len() < 4 || points.len() % 2 != 0 || !offset.is_finite() {
        return Ok(false);
    }
    Ok(py.detach(|| {
        let points = points
            .as_chunks::<2>()
            .0
            .iter()
            .map(|point| [point[0] + offset, point[1]]);
        // A matching first and last vertex is treated as a closed subpath.
        let closed = points.clone().next() == points.clone().next_back();
        image.draw(points, square_caps && !closed, color);
        true
    }))
}

#[pyfunction]
pub fn _carbon_plot_raster_bars(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    clip: [i32; 4],
    shapes: Vec<([[f64; 2]; 5], u32)>,
    domain: [f64; 4],
    rect: [f64; 4],
) -> PyResult<bool> {
    let Some(mut image) = RasterImage::new(pixels.as_slice_mut()?, extent, clip) else {
        return Ok(false);
    };
    Ok(py.detach(|| {
        let mut bars = Vec::with_capacity(shapes.len());
        for ([a, b, c, d, close], color) in shapes {
            let color = color.to_le_bytes();
            if color[..3].iter().any(|&channel| channel > color[3]) {
                return false;
            }
            if a != close || a[1] != b[1] || b[0] != c[0] || c[1] != d[1] || d[0] != a[0] {
                return false;
            }
            let [x0, y0] = mapped(a[0], a[1], domain, rect);
            let [x1, y1] = mapped(c[0], c[1], domain, rect);
            if ![x0, y0, x1, y1].into_iter().all(|v| v.abs() <= 30_000.) {
                return false;
            }
            let clockwise = (x1 > x0) == (y1 > y0);
            let bounds =
                [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)].map(|v| (v * 64.).round() as i32);
            if bounds[0] < bounds[2] && bounds[1] < bounds[3] {
                bars.push((bounds, clockwise, color));
            }
        }
        for (bounds, clockwise, color) in bars {
            image.fill_rectangle(bounds, clockwise, color);
        }
        true
    }))
}

#[pyfunction(signature = (pixels, extent, rows, columns, colors, missing, border, plan=None))]
pub fn _carbon_plot_raster_heatmap(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    rows: Vec<(usize, f64, f64)>,
    columns: Vec<(usize, f64, f64)>,
    colors: Vec<Vec<Option<u32>>>,
    missing: u32,
    border: [u8; 3],
    plan: Option<PyRef<'_, HeatmapRasterPlan>>,
) -> PyResult<bool> {
    let pixels = pixels.as_slice_mut()?;
    let (rows, columns) = plan
        .as_ref()
        .map_or((rows.as_slice(), columns.as_slice()), |plan| {
            (plan.core.rows.as_slice(), plan.core.columns.as_slice())
        });
    Ok(py.detach(|| {
        carbonplot_core::paint::heatmap::rasterize(
            pixels, extent, rows, columns, &colors, missing, border,
        )
    }))
}
