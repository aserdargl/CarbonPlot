//! `import carbonplot`: charts from Python arrays to PNG, SVG and PDF.
#![allow(clippy::too_many_arguments)]
use carbonplot_core::{
    export::StagedExport,
    field::FieldRequest,
    main_plot::{
        AxisScale, MissingData, PlotConfig, PlotKind, PlotRequest, PlotResult, SeriesEntry,
        SeriesGeometry, SeriesStyle,
    },
};
use carbonplot_headless_2d::{
    encode_png_to, Chart, ChartOptions, FieldOptions, FieldStyle, LegendPosition, Panels,
};
use numpy::{PyArray1, PyArray2, PyArrayMethods, PyUntypedArrayMethods};
use pyo3::{
    exceptions::{PyFileNotFoundError, PyValueError},
    prelude::*,
    types::{PyBytes, PyDict},
};
use std::{path::PathBuf, sync::Arc};

fn invalid(error: impl ToString) -> PyErr {
    PyValueError::new_err(error.to_string())
}

fn numpy_array<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let options = PyDict::new(value.py());
    options.set_item("dtype", "float64")?;
    options.set_item("order", "C")?;
    let numpy = value.py().import("numpy")?;
    numpy.call_method("asarray", (value,), Some(&options))
}

fn column(value: &Bound<'_, PyAny>, name: &str) -> PyResult<Vec<f64>> {
    let array = numpy_array(value)?;
    let array = array
        .cast::<PyArray1<f64>>()
        .map_err(|_| invalid(format!("{name} must be one-dimensional")))?;
    Ok(array.to_vec()?)
}

fn optional(value: Option<&Bound<'_, PyAny>>, name: &str) -> PyResult<Option<Vec<f64>>> {
    value.map(|value| column(value, name)).transpose()
}

fn parse_color(text: &str) -> PyResult<[u8; 4]> {
    let digits = text.strip_prefix('#').unwrap_or("");
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid(format!("Expected a #rrggbb color, got {text:?}")));
    }
    let value = u32::from_str_radix(digits, 16).map_err(invalid)?;
    let [_, r, g, b] = value.to_be_bytes();
    Ok([r, g, b, 255])
}

fn parse_scale(text: &str) -> PyResult<AxisScale> {
    match text {
        "linear" => Ok(AxisScale::Linear),
        "log" => Ok(AxisScale::Log10),
        "symlog" => Ok(AxisScale::SymLog(1.0)),
        _ => Err(invalid(format!("Unknown axis scale {text:?}"))),
    }
}

/// Fixed axis ranges in data units. `None` keeps the automatic range.
#[derive(Clone, Copy, Default)]
struct Limits([Option<[f64; 2]>; 2]);

impl Limits {
    fn check(self, scales: [AxisScale; 2]) -> Result<Self, String> {
        for (name, (limits, scale)) in ["xlim", "ylim"].iter().zip(self.0.iter().zip(scales)) {
            let Some([low, high]) = *limits else { continue };
            if !(scale.accepts(low) && scale.accepts(high) && low < high) {
                return Err(format!(
                    "{name} must be increasing and lie on the axis scale, got ({low}, {high})"
                ));
            }
        }
        Ok(self)
    }

    /// Fix the ranges that were given on a finished chart.
    fn apply<'a>(
        self,
        chart: Chart<'a>,
        scales: [AxisScale; 2],
        rebuild: impl FnOnce([f64; 4]) -> Result<Chart<'a>, String>,
    ) -> Result<Chart<'a>, String> {
        if self.0 == [None; 2] {
            return Ok(chart);
        }
        let mut bounds = chart.domain(None);
        for (axis, limits) in self.0.into_iter().enumerate() {
            if let Some(limits) = limits {
                bounds[2 * axis] = scales[axis].transform(limits[0]);
                bounds[2 * axis + 1] = scales[axis].transform(limits[1]);
            }
        }
        rebuild(bounds)
    }
}

/// Say what a chart would leave out without a trace.
fn check_drawn(plot: &PlotResult<'_>) -> Result<(), String> {
    let kind = plot.request.config.kind;
    let [x_scale, y_scale] = plot.scales();
    for (index, entry) in plot.request.entries.iter().enumerate() {
        let name = entry.name;
        // Leaving finite observations out would change the statistics.
        let outside = |values: &[f64], scale: AxisScale| {
            values.iter().any(|v| v.is_finite() && !scale.accepts(*v))
        };
        let dropped = match kind {
            PlotKind::Histogram => outside(entry.y, x_scale),
            PlotKind::ScatterFit => outside(entry.x, x_scale) || outside(entry.y, y_scale),
            kind if kind.is_summary() => outside(entry.y, y_scale),
            _ => false,
        };
        if dropped {
            return Err(format!(
                "Series {name:?} has zero or negative values, which a log axis cannot show. Use \"symlog\" or remove them"
            ));
        }
        if let SeriesGeometry::Fit { x, .. } = plot.geometry(index) {
            if x.first() == x.last() {
                return Err(format!(
                    "Series {name:?} needs at least two different x values for a fit"
                ));
            }
        }
    }
    Ok(())
}

const RAMPS: [(&str, &[[u8; 3]]); 3] = [
    (
        "viridis",
        &[
            [68, 1, 84],
            [71, 45, 123],
            [59, 82, 139],
            [44, 114, 142],
            [33, 145, 140],
            [40, 174, 128],
            [94, 201, 98],
            [173, 220, 48],
            [253, 231, 37],
        ],
    ),
    ("gray", &[[255, 255, 255], [0, 0, 0]]),
    (
        "red_blue",
        &[
            [178, 24, 43],
            [239, 138, 98],
            [253, 219, 199],
            [247, 247, 247],
            [209, 229, 240],
            [103, 169, 207],
            [33, 102, 172],
        ],
    ),
];

/// A named ramp or a list of `#rrggbb` colors from low to high.
fn parse_colors(value: Option<&Bound<'_, PyAny>>) -> PyResult<Vec<[u8; 3]>> {
    let Some(value) = value else {
        return Ok(FieldOptions::default().colors);
    };
    if let Ok(name) = value.extract::<String>() {
        if name == "blues" {
            return Ok(FieldOptions::default().colors);
        }
        let ramp = RAMPS.iter().find(|(known, _)| *known == name);
        return ramp
            .map(|(_, colors)| colors.to_vec())
            .ok_or_else(|| invalid(format!("Unknown color ramp {name:?}")));
    }
    let colors: Vec<String> = value.extract()?;
    if colors.len() < 2 {
        return Err(invalid("Expected at least two colors"));
    }
    let parse = |text: &String| parse_color(text).map(|[r, g, b, _]| [r, g, b]);
    colors.iter().map(parse).collect()
}

fn parse_legend(text: &str) -> PyResult<LegendPosition> {
    Ok(match text {
        "auto" => LegendPosition::Auto,
        "top_right" => LegendPosition::TopRight,
        "top_left" => LegendPosition::TopLeft,
        "bottom_right" => LegendPosition::BottomRight,
        "bottom_left" => LegendPosition::BottomLeft,
        "outside_right" => LegendPosition::OutsideRight,
        "hidden" => LegendPosition::Hidden,
        _ => return Err(invalid(format!("Unknown legend position {text:?}"))),
    })
}

/// The first readable common sans-serif font.
fn load_font(path: Option<PathBuf>) -> PyResult<Arc<[u8]>> {
    if let Some(path) = path {
        return Ok(std::fs::read(path)?.into());
    }
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into());
    let candidates = [
        format!("{windows}/Fonts/segoeui.ttf"),
        format!("{windows}/Fonts/arial.ttf"),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into(),
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf".into(),
        "/usr/share/fonts/TTF/DejaVuSans.ttf".into(),
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf".into(),
        "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf".into(),
        "/System/Library/Fonts/Supplemental/Arial.ttf".into(),
    ];
    candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
        .map(Into::into)
        .ok_or_else(|| PyFileNotFoundError::new_err("No system font found. Pass font=<path.ttf>"))
}

#[derive(Clone)]
struct Series {
    name: String,
    x: Vec<f64>,
    y: Vec<f64>,
    x_err: Option<Vec<f64>>,
    y_err: Option<Vec<f64>>,
    style: SeriesStyle,
}

impl Series {
    fn entry(&self) -> SeriesEntry<'_> {
        SeriesEntry {
            id: &self.name,
            name: &self.name,
            x: &self.x,
            y: &self.y,
            x_err: self.x_err.as_deref(),
            y_err: self.y_err.as_deref(),
            style: self.style,
        }
    }
}

#[derive(Clone)]
enum Content {
    Series {
        kind: PlotKind,
        scales: [AxisScale; 2],
        series: Vec<Series>,
    },
    Field {
        x: Vec<f64>,
        y: Vec<f64>,
        z: Vec<f64>,
        style: FieldOptions,
    },
}

#[derive(Clone)]
struct Panel {
    content: Content,
    options: ChartOptions,
    limits: Limits,
    font: Arc<[u8]>,
}

impl Panel {
    fn entries(&self) -> Vec<SeriesEntry<'_>> {
        match &self.content {
            Content::Series { series, .. } => series.iter().map(Series::entry).collect(),
            Content::Field { .. } => Vec::new(),
        }
    }

    fn limited<'a>(
        &self,
        build: impl Fn(&ChartOptions) -> Result<Chart<'a>, String>,
        scales: [AxisScale; 2],
    ) -> Result<Chart<'a>, String> {
        let limits = self.limits.check(scales)?;
        limits.apply(build(&self.options)?, scales, |bounds| {
            build(&ChartOptions {
                bounds: Some(bounds),
                ..self.options.clone()
            })
        })
    }

    fn check(&self) -> PyResult<()> {
        self.chart(&self.entries()).map(drop).map_err(invalid)
    }

    fn chart<'a>(&'a self, entries: &'a [SeriesEntry<'a>]) -> Result<Chart<'a>, String> {
        match &self.content {
            Content::Series { kind, scales, .. } => {
                let config = PlotConfig {
                    title: &self.options.title,
                    kind: *kind,
                    scales: *scales,
                    missing: MissingData::Gap,
                    ..Default::default()
                };
                let plot = PlotRequest { config, entries };
                let plot = plot.prepare().map_err(|e| e.to_string())?;
                check_drawn(&plot)?;
                let scales = plot.scales();
                let build = |options: &ChartOptions| {
                    Chart::from_plot(&plot, &self.font, options).map_err(str::to_owned)
                };
                self.limited(build, scales)
            }
            Content::Field { x, y, z, style } => {
                let field = FieldRequest { x, y, z }
                    .prepare()
                    .map_err(|e| e.to_string())?;
                let build = |options: &ChartOptions| {
                    Chart::from_field(&field, &self.font, options, style).map_err(str::to_owned)
                };
                self.limited(build, [AxisScale::Linear; 2])
            }
        }
    }
}

/// A chart or page of charts that can be saved.
#[pyclass(module = "carbonplot")]
struct Figure {
    panels: Vec<Panel>,
    columns: usize,
    size: [u32; 2],
}

enum Format {
    Svg,
    Pdf,
    Png(f32),
}

impl Figure {
    fn single(
        content: Content,
        options: ChartOptions,
        limits: Limits,
        font: Option<PathBuf>,
    ) -> PyResult<Self> {
        let size = [options.width, options.height];
        let panel = Panel {
            content,
            options,
            limits,
            font: load_font(font)?,
        };
        panel.check()?;
        Ok(Self {
            panels: vec![panel],
            columns: 1,
            size,
        })
    }

    fn panels<'a>(&'a self, entries: &'a [Vec<SeriesEntry<'a>>]) -> Result<Panels<'a>, String> {
        let charts = self.panels.iter().zip(entries);
        let charts = charts.map(|(panel, entries)| panel.chart(entries));
        let charts = charts.collect::<Result<_, _>>()?;
        Panels::new(charts, self.columns, self.size).map_err(Into::into)
    }

    fn encode(&self, format: Format) -> Result<Vec<u8>, String> {
        let entries: Vec<_> = self.panels.iter().map(Panel::entries).collect();
        let panels = self.panels(&entries)?;
        let mut output = Vec::new();
        match format {
            Format::Svg => panels.write_svg(&mut output),
            Format::Pdf => panels.write_pdf(&mut output),
            Format::Png(scale) => {
                let image = panels.render(scale)?;
                let size = [image.width(), image.height()];
                let density = (3780. * scale).round() as u32;
                encode_png_to(&mut output, image.data(), size, density, true)
            }
        }
        .map_err(|e| e.to_string())?;
        Ok(output)
    }
}

#[pymethods]
impl Figure {
    #[pyo3(signature = (x, y, *, name="", color=None, line_width=None, x_err=None, y_err=None))]
    fn add<'py>(
        mut slf: PyRefMut<'py, Self>,
        x: &Bound<'py, PyAny>,
        y: &Bound<'py, PyAny>,
        name: &str,
        color: Option<&str>,
        line_width: Option<f32>,
        x_err: Option<&Bound<'py, PyAny>>,
        y_err: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let added = read_series(x, y, name, color, line_width, x_err, y_err)?;
        let [panel] = slf.panels.as_mut_slice() else {
            return Err(invalid("Add series before combining figures"));
        };
        let mut next = panel.clone();
        match &mut next.content {
            Content::Series { kind, series, .. } if !kind.is_summary() => series.push(added),
            _ => return Err(invalid("Only figures made by plot() accept more series")),
        }
        next.check()?;
        *panel = next;
        Ok(slf)
    }

    #[pyo3(signature = (path, *, scale=1.0))]
    fn save(&self, py: Python<'_>, path: PathBuf, scale: f32) -> PyResult<()> {
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let format = match extension.to_ascii_lowercase().as_str() {
            "svg" => Format::Svg,
            "pdf" => Format::Pdf,
            "png" => Format::Png(scale),
            _ => return Err(invalid("Expected a .png, .svg or .pdf path")),
        };
        let bytes = py.detach(|| self.encode(format)).map_err(invalid)?;
        // A failed write leaves an existing file as it was.
        let stage = StagedExport::for_svg(path)?;
        std::fs::write(stage.output(), bytes)?;
        Ok(stage.finish(None)?)
    }

    fn to_pdf<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
        let bytes = py.detach(|| self.encode(Format::Pdf)).map_err(invalid)?;
        Ok(PyBytes::new(py, &bytes))
    }

    fn to_svg(&self, py: Python<'_>) -> PyResult<String> {
        let bytes = py.detach(|| self.encode(Format::Svg)).map_err(invalid)?;
        String::from_utf8(bytes).map_err(invalid)
    }

    #[pyo3(signature = (*, scale=1.0))]
    fn to_png<'py>(&self, py: Python<'py>, scale: f32) -> PyResult<Bound<'py, PyBytes>> {
        let format = Format::Png(scale);
        let bytes = py.detach(|| self.encode(format)).map_err(invalid)?;
        Ok(PyBytes::new(py, &bytes))
    }

    fn _repr_svg_(&self, py: Python<'_>) -> PyResult<String> {
        self.to_svg(py)
    }
}

fn read_series(
    x: &Bound<'_, PyAny>,
    y: &Bound<'_, PyAny>,
    name: &str,
    color: Option<&str>,
    line_width: Option<f32>,
    x_err: Option<&Bound<'_, PyAny>>,
    y_err: Option<&Bound<'_, PyAny>>,
) -> PyResult<Series> {
    Ok(Series {
        name: name.into(),
        x: column(x, "x")?,
        y: column(y, "y")?,
        x_err: optional(x_err, "x_err")?,
        y_err: optional(y_err, "y_err")?,
        style: SeriesStyle {
            color: color.map(parse_color).transpose()?,
            line_width,
        },
    })
}

fn chart_options(title: &str, x_label: &str, y_label: &str, size: [u32; 2]) -> ChartOptions {
    ChartOptions {
        width: size[0],
        height: size[1],
        title: title.into(),
        x_label: x_label.into(),
        y_label: y_label.into(),
        line_width: 1.8,
        minor_grid: false,
        ..Default::default()
    }
}

#[pyfunction]
#[pyo3(signature = (x, y, *, kind="line", name="", color=None, line_width=None, x_err=None, y_err=None, title="", x_label="", y_label="", x_scale="linear", y_scale="linear", xlim=None, ylim=None, legend="auto", size=[960, 600], font=None))]
fn plot(
    x: &Bound<'_, PyAny>,
    y: &Bound<'_, PyAny>,
    kind: &str,
    name: &str,
    color: Option<&str>,
    line_width: Option<f32>,
    x_err: Option<&Bound<'_, PyAny>>,
    y_err: Option<&Bound<'_, PyAny>>,
    title: &str,
    x_label: &str,
    y_label: &str,
    x_scale: &str,
    y_scale: &str,
    xlim: Option<[f64; 2]>,
    ylim: Option<[f64; 2]>,
    legend: &str,
    size: [u32; 2],
    font: Option<PathBuf>,
) -> PyResult<Figure> {
    let kind = match kind {
        "line" => PlotKind::Line,
        "scatter" => PlotKind::Scatter,
        "line_markers" => PlotKind::LineMarkers,
        "bar" => PlotKind::Bar,
        "scatter_fit" => PlotKind::ScatterFit,
        _ => return Err(invalid(format!("Unknown plot kind {kind:?}"))),
    };
    let content = Content::Series {
        kind,
        scales: [parse_scale(x_scale)?, parse_scale(y_scale)?],
        series: vec![read_series(x, y, name, color, line_width, x_err, y_err)?],
    };
    let mut options = chart_options(title, x_label, y_label, size);
    options.legend_position = parse_legend(legend)?;
    Figure::single(content, options, Limits([xlim, ylim]), font)
}

#[pyfunction]
#[pyo3(signature = (groups, *, kind="box", title="", x_label="", y_label="", x_scale="linear", y_scale="linear", xlim=None, ylim=None, legend="auto", size=[960, 600], font=None))]
fn summary(
    groups: &Bound<'_, PyAny>,
    kind: &str,
    title: &str,
    x_label: &str,
    y_label: &str,
    x_scale: &str,
    y_scale: &str,
    xlim: Option<[f64; 2]>,
    ylim: Option<[f64; 2]>,
    legend: &str,
    size: [u32; 2],
    font: Option<PathBuf>,
) -> PyResult<Figure> {
    let kind = match kind {
        "box" => PlotKind::Box,
        "violin" => PlotKind::Violin,
        "histogram" => PlotKind::Histogram,
        "mean" => PlotKind::MeanBar,
        "mean_sd" => PlotKind::MeanSd,
        _ => return Err(invalid(format!("Unknown summary kind {kind:?}"))),
    };
    let mut series = Vec::new();
    for item in groups.call_method0("items")?.try_iter()? {
        let (name, values): (String, Bound<'_, PyAny>) = item?.extract()?;
        series.push(Series {
            y: column(&values, &name)?,
            name,
            x: Vec::new(),
            x_err: None,
            y_err: None,
            style: SeriesStyle::default(),
        });
    }
    let content = Content::Series {
        kind,
        scales: [parse_scale(x_scale)?, parse_scale(y_scale)?],
        series,
    };
    let mut options = chart_options(title, x_label, y_label, size);
    options.legend_position = parse_legend(legend)?;
    Figure::single(content, options, Limits([xlim, ylim]), font)
}

fn field(
    z: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    y: Option<&Bound<'_, PyAny>>,
    style: FieldOptions,
    options: ChartOptions,
    limits: Limits,
    font: Option<PathBuf>,
) -> PyResult<Figure> {
    let array = numpy_array(z)?;
    let array = array
        .cast::<PyArray2<f64>>()
        .map_err(|_| invalid("z must be two-dimensional"))?;
    let [rows, columns] = [array.shape()[0], array.shape()[1]];
    let centers = |given: Option<Vec<f64>>, count: usize, name: &str, side: &str| match given {
        Some(given) if given.len() != count => Err(invalid(format!(
            "{name} has {} values but z has {count} {side}",
            given.len()
        ))),
        Some(given) => Ok(given),
        None => Ok((0..count).map(|i| i as f64).collect()),
    };
    let content = Content::Field {
        x: centers(optional(x, "x")?, columns, "x", "columns")?,
        y: centers(optional(y, "y")?, rows, "y", "rows")?,
        // asarray with C order keeps rows contiguous.
        z: array.readonly().as_array().iter().copied().collect(),
        style,
    };
    Figure::single(content, options, limits, font)
}

#[pyfunction]
#[pyo3(signature = (z, x=None, y=None, *, limits=None, colors=None, title="", x_label="", y_label="", xlim=None, ylim=None, size=[960, 600], font=None))]
fn heatmap(
    z: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    y: Option<&Bound<'_, PyAny>>,
    limits: Option<[f64; 2]>,
    colors: Option<&Bound<'_, PyAny>>,
    title: &str,
    x_label: &str,
    y_label: &str,
    xlim: Option<[f64; 2]>,
    ylim: Option<[f64; 2]>,
    size: [u32; 2],
    font: Option<PathBuf>,
) -> PyResult<Figure> {
    let style = FieldOptions {
        limits,
        colors: parse_colors(colors)?,
        ..Default::default()
    };
    let options = chart_options(title, x_label, y_label, size);
    field(z, x, y, style, options, Limits([xlim, ylim]), font)
}

#[pyfunction]
#[pyo3(signature = (z, x=None, y=None, *, levels=None, colors=None, title="", x_label="", y_label="", xlim=None, ylim=None, size=[960, 600], font=None))]
fn contour(
    z: &Bound<'_, PyAny>,
    x: Option<&Bound<'_, PyAny>>,
    y: Option<&Bound<'_, PyAny>>,
    levels: Option<&Bound<'_, PyAny>>,
    colors: Option<&Bound<'_, PyAny>>,
    title: &str,
    x_label: &str,
    y_label: &str,
    xlim: Option<[f64; 2]>,
    ylim: Option<[f64; 2]>,
    size: [u32; 2],
    font: Option<PathBuf>,
) -> PyResult<Figure> {
    let levels = match levels {
        None => FieldStyle::Contour(10),
        Some(value) => match value.extract::<usize>() {
            Ok(count) => FieldStyle::Contour(count),
            Err(_) => FieldStyle::Levels(column(value, "levels")?),
        },
    };
    let style = FieldOptions {
        style: levels,
        colors: parse_colors(colors)?,
        ..Default::default()
    };
    let options = chart_options(title, x_label, y_label, size);
    field(z, x, y, style, options, Limits([xlim, ylim]), font)
}

#[pyfunction]
#[pyo3(signature = (figures, *, columns=2, size=[1200, 800]))]
fn grid(figures: Vec<PyRef<'_, Figure>>, columns: usize, size: [u32; 2]) -> PyResult<Figure> {
    let mut panels = Vec::new();
    for figure in &figures {
        let [panel] = figure.panels.as_slice() else {
            return Err(invalid("A grid cannot contain another grid"));
        };
        panels.push(panel.clone());
    }
    let figure = Figure {
        panels,
        // One figure in the default two columns fills the page.
        columns: columns.min(figures.len()),
        size,
    };
    let entries: Vec<_> = figure.panels.iter().map(Panel::entries).collect();
    figure.panels(&entries).map_err(invalid)?;
    drop(entries);
    Ok(figure)
}

#[pymodule]
fn carbonplot(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_class::<Figure>()?;
    m.add_function(wrap_pyfunction!(plot, m)?)?;
    m.add_function(wrap_pyfunction!(summary, m)?)?;
    m.add_function(wrap_pyfunction!(heatmap, m)?)?;
    m.add_function(wrap_pyfunction!(contour, m)?)?;
    m.add_function(wrap_pyfunction!(grid, m)?)
}
