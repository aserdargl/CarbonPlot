//! Charts described as data: JSON for the settings and number arrays for the
//! samples. The Python package and the browser build share this interface.
//!
//! ```json
//! {"title": "Waves", "x": {"scale": "log"}, "theme": "dark", "layers": [
//!   {"kind": "line", "x": [1, 10, 100], "y": [0, 2, 1], "name": "A"},
//!   {"kind": "hline", "at": 1.5, "dash": "dashed"}
//! ]}
//! ```
use crate::{
    axis::AxisOptions,
    chart::LegendPosition,
    layer::{with_alpha, Arrow, Label, Layer, Mark, Pen, Rgba},
    ramps::ramp,
    types::{
        basic::{self, BarOptions, Stacking, StepAt},
        dash_pattern, engineering, general,
        scene::{Camera, Scene, SurfaceStyle},
        science::{self, VectorField},
        stats, Curve, Plot, Shape, Style,
    },
    Chart, ChartOptions, FieldOptions, FieldStyle, MarkerShape, Panels, Theme,
};
use carbonplot_core::{
    field::FieldRequest,
    main_plot::{AxisScale, MissingData, PlotConfig, PlotKind, PlotRequest, SeriesEntry},
    science::FitModel,
    units::KelvinAffine,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{Map, Value};
use std::{cell::RefCell, collections::BTreeMap, collections::BTreeSet, sync::Arc};

type Outcome<T> = Result<T, String>;

/// One layer: its type, its settings and its number columns.
#[derive(Clone, Debug, Default)]
pub struct LayerSpec {
    pub kind: String,
    pub options: Map<String, Value>,
    /// Samples by name. Number arrays in `options` work as well.
    pub columns: BTreeMap<String, Arc<[f64]>>,
}

impl<'de> Deserialize<'de> for LayerSpec {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let mut options = Map::deserialize(input)?;
        let Some(Value::String(kind)) = options.remove("kind") else {
            return Err(serde::de::Error::custom("A layer needs a kind"));
        };
        Ok(Self {
            kind,
            options,
            columns: BTreeMap::new(),
        })
    }
}

/// One chart with its layers.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ChartSpec {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub y2_label: String,
    pub z_label: String,
    pub colorbar_label: String,
    /// Logical pixels.
    pub size: Option<[u32; 2]>,
    /// A name, or an object with changes to the theme named by `base`.
    pub theme: Value,
    pub legend: LegendPosition,
    pub grid: Option<bool>,
    pub minor_grid: bool,
    pub zero_line: Option<bool>,
    pub axes: Option<bool>,
    pub equal: bool,
    pub x: AxisOptions,
    pub y: AxisOptions,
    pub y2: AxisOptions,
    /// Azimuth and elevation in degrees for three-dimensional layers.
    pub camera: Option<[f64; 2]>,
    pub layers: Vec<LayerSpec>,
    pub insets: Vec<Inset>,
    /// First column and row on a page, then the number of columns and rows.
    pub cell: Option<[usize; 4]>,
}

/// A small chart on top of another one.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inset {
    /// Left, top, width and height from 0 to 1 of the outer chart.
    pub at: [f64; 4],
    pub chart: ChartSpec,
}

/// Several charts on a grid of cells.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PageSpec {
    pub charts: Vec<ChartSpec>,
    pub size: Option<[u32; 2]>,
    /// Two unless set, and never more than the charts need.
    pub columns: Option<usize>,
    /// Relative sizes of the columns and rows.
    pub widths: Option<Vec<f64>>,
    pub heights: Option<Vec<f64>>,
}

impl LayerSpec {
    /// Take the columns that `{"$column": n}` refers to.
    fn attach(&mut self, columns: &[Arc<[f64]>]) -> Outcome<()> {
        let mut found = Vec::new();
        for (key, value) in &self.options {
            if let Some(number) = value.get("$column") {
                let index = number.as_u64().and_then(|n| usize::try_from(n).ok());
                let column = index.and_then(|i| columns.get(i));
                let column = column.ok_or_else(|| format!("{key:?} refers to a missing column"))?;
                found.push((key.clone(), column.clone()));
            }
        }
        for (key, column) in found {
            self.options.remove(&key);
            self.columns.insert(key, column);
        }
        Ok(())
    }

    /// Add samples to the end of the number columns, for live data. With a
    /// limit, the oldest samples leave.
    pub fn append(&mut self, samples: &[(&str, &[f64])], limit: Option<usize>) -> Outcome<()> {
        let mut next = Vec::new();
        for (key, added) in samples {
            let mut column = match (self.columns.get(*key), self.options.get(*key)) {
                (Some(column), _) => column.to_vec(),
                (None, Some(Value::Array(values))) => values
                    .iter()
                    .map(|v| v.as_f64().unwrap_or(f64::NAN))
                    .collect(),
                _ => return Err(format!("{} has no column {key:?}", self.kind)),
            };
            column.extend_from_slice(added);
            let start = limit.map_or(0, |limit| column.len().saturating_sub(limit));
            next.push(((*key).to_owned(), Arc::from(&column[start..])));
        }
        for (key, column) in next {
            self.options.remove(&key);
            self.columns.insert(key, column);
        }
        Ok(())
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn parse_color(text: &str) -> Outcome<Rgba> {
    let error = || format!("Expected a #rrggbb color, got {text:?}");
    let digits = text.strip_prefix('#').ok_or_else(error)?;
    let value = u32::from_str_radix(digits, 16).map_err(|_| error())?;
    if digits.starts_with('+') {
        return Err(error());
    }
    Ok(match digits.len() {
        3 => {
            let [r, g, b] = [8, 4, 0].map(|shift| ((value >> shift & 15) * 17) as u8);
            [r, g, b, 255]
        }
        6 => (value << 8 | 255).to_be_bytes(),
        8 => value.to_be_bytes(),
        _ => return Err(error()),
    })
}

/// Replace every color text by numbers.
fn resolve_colors(value: &mut Value) -> Outcome<()> {
    match value {
        Value::String(text) if text.starts_with('#') => {
            *value = parse_color(text)?.to_vec().into();
        }
        Value::Array(items) => items.iter_mut().try_for_each(resolve_colors)?,
        Value::Object(map) => map.values_mut().try_for_each(resolve_colors)?,
        _ => {}
    }
    Ok(())
}

fn parse_theme(value: &Value) -> Outcome<Theme> {
    let named = |name: &str| {
        Theme::named(name).ok_or_else(|| {
            let known = Theme::NAMES.join(", ");
            format!("Unknown theme {name:?}. Use one of: {known}")
        })
    };
    match value {
        Value::Null => Ok(Theme::default()),
        Value::String(name) => named(name),
        Value::Object(changes) => {
            let mut changes = changes.clone();
            let base = match changes.remove("base") {
                None => Theme::default(),
                Some(Value::String(name)) => named(&name)?,
                Some(_) => return Err("The theme base must be a name".into()),
            };
            let mut merged = serde_json::to_value(base).map_err(|e| e.to_string())?;
            for (key, mut change) in changes {
                resolve_colors(&mut change)?;
                merged[key] = change;
            }
            serde_json::from_value(merged).map_err(|e| format!("Invalid theme: {e}"))
        }
        _ => Err("Expected a theme name or an object".into()),
    }
}

/// Reads the settings of one layer and remembers which were used.
struct Args<'s> {
    spec: &'s LayerSpec,
    used: RefCell<BTreeSet<&'s str>>,
}

impl<'s> Args<'s> {
    fn new(spec: &'s LayerSpec) -> Self {
        Self {
            spec,
            used: RefCell::default(),
        }
    }

    fn option(&self, key: &str) -> Option<&'s Value> {
        let (key, value) = self.spec.options.get_key_value(key)?;
        self.used.borrow_mut().insert(key);
        (!value.is_null()).then_some(value)
    }

    fn get<T: DeserializeOwned>(&self, key: &str) -> Outcome<Option<T>> {
        let parse = |value: &Value| {
            T::deserialize(value).map_err(|e| format!("Invalid {key:?} of {}: {e}", self.spec.kind))
        };
        self.option(key).map(parse).transpose()
    }

    fn or<T: DeserializeOwned>(&self, key: &str, default: T) -> Outcome<T> {
        Ok(self.get(key)?.unwrap_or(default))
    }

    fn need<T: DeserializeOwned>(&self, key: &str) -> Outcome<T> {
        self.get(key)?
            .ok_or_else(|| format!("{} needs {key:?}", self.spec.kind))
    }

    fn maybe(&self, key: &str) -> Outcome<Option<Vec<f64>>> {
        if let Some((key, column)) = self.spec.columns.get_key_value(key) {
            self.used.borrow_mut().insert(key);
            return Ok(Some(column.to_vec()));
        }
        let column: Option<Vec<Option<f64>>> = self.get(key)?;
        // JSON has no NaN, so null marks a gap.
        Ok(column.map(|c| c.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect()))
    }

    fn column(&self, key: &str) -> Outcome<Vec<f64>> {
        self.maybe(key)?
            .ok_or_else(|| format!("{} needs {key:?}", self.spec.kind))
    }

    fn columns<const N: usize>(&self, keys: [&str; N]) -> Outcome<[Vec<f64>; N]> {
        let mut columns = [const { Vec::new() }; N];
        for (column, key) in columns.iter_mut().zip(keys) {
            *column = self.column(key)?;
        }
        Ok(columns)
    }

    /// Named columns: `values.0`, `values.1` and so on, or an array of arrays.
    fn groups(&self) -> Outcome<Vec<(String, Vec<f64>)>> {
        let mut columns = Vec::new();
        while let Some(column) = {
            let key = format!("values.{}", columns.len());
            self.spec
                .columns
                .contains_key(&key)
                .then(|| self.column(&key))
        } {
            columns.push(column?);
        }
        if columns.is_empty() {
            let lists: Vec<Vec<Option<f64>>> = self.or("values", Vec::new())?;
            let list = |c: Vec<Option<f64>>| c.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect();
            columns = lists.into_iter().map(list).collect();
        }
        let names: Vec<String> = self.or("names", vec![String::new(); columns.len()])?;
        if columns.is_empty() || names.len() != columns.len() {
            return Err(format!("{} needs one name per group", self.spec.kind));
        }
        Ok(names.into_iter().zip(columns).collect())
    }

    fn color(&self, key: &str) -> Outcome<Option<Rgba>> {
        let text: Option<String> = self.get(key)?;
        text.map(|t| parse_color(&t)).transpose()
    }

    /// Colors for `count` items: the given ones or the theme's.
    fn palette(&self, count: usize, first: usize, theme: &Theme) -> Outcome<Vec<Rgba>> {
        let given: Option<Vec<String>> = self.get("colors")?;
        match given {
            Some(given) if given.is_empty() => Err("Expected at least one color".into()),
            Some(given) => {
                let colors: Vec<_> = given
                    .iter()
                    .map(|c| parse_color(c))
                    .collect::<Outcome<_>>()?;
                Ok(colors.iter().copied().cycle().take(count).collect())
            }
            None => Ok((first..first + count).map(|i| theme.color(i)).collect()),
        }
    }

    fn ramp(&self, key: &str) -> Outcome<Option<Vec<[u8; 3]>>> {
        Ok(match self.option(key) {
            None => None,
            Some(Value::String(name)) => {
                Some(ramp(name).ok_or_else(|| format!("Unknown color ramp {name:?}"))?)
            }
            Some(value) => {
                let colors: Vec<String> = Vec::deserialize(value).map_err(|e| e.to_string())?;
                if colors.len() < 2 {
                    return Err("Expected at least two colors".into());
                }
                let parse = |c: &String| parse_color(c).map(|[r, g, b, _]| [r, g, b]);
                Some(colors.iter().map(parse).collect::<Outcome<_>>()?)
            }
        })
    }

    fn field(&self, style: FieldStyle) -> Outcome<FieldOptions> {
        let base = FieldOptions::default();
        Ok(FieldOptions {
            style,
            colors: self.ramp("colors")?.unwrap_or(base.colors),
            limits: self.get("limits")?,
        })
    }

    fn dash(&self) -> Outcome<Option<Vec<f64>>> {
        match self.option("dash") {
            None => Ok(None),
            Some(Value::String(name)) => {
                dash_pattern(name).ok_or_else(|| format!("Unknown dash {name:?}"))
            }
            Some(value) => Vec::deserialize(value).map(Some).map_err(|e| e.to_string()),
        }
    }

    fn style(&self, theme: &Theme, index: usize) -> Outcome<Style> {
        let mut style = Style::themed(theme, index);
        style.name = self.or("name", String::new())?;
        style.color = match self.option("color") {
            // A curve in the color of its data.
            Some(Value::String(text)) if text == PREVIOUS => theme.color(index.saturating_sub(1)),
            _ => self.color("color")?.unwrap_or(style.color),
        };
        style.width = self.or("width", style.width)?;
        style.dash = self.dash()?;
        style.fill_alpha = self.or("fill_alpha", style.fill_alpha)?;
        let alpha: f64 = self.or("alpha", 1.)?;
        if !(0. ..=1.).contains(&alpha) || !(0. ..=1.).contains(&style.fill_alpha) {
            return Err("Expected opacities from 0 to 1".into());
        }
        style.color = with_alpha(style.color, alpha);
        style.marker.shape = self.or("marker", MarkerShape::Circle)?;
        style.marker.diameter = self.or("marker_size", style.marker.diameter)?;
        style.marker.outline = self.color("marker_outline")?;
        Ok(style)
    }

    fn finish(&self) -> Outcome<()> {
        let used = self.used.borrow();
        let options = self.spec.options.keys();
        let mut keys = options.chain(self.spec.columns.keys());
        match keys.find(|k| !used.contains(k.as_str())) {
            Some(key) => Err(format!("{} does not accept {key:?}", self.spec.kind)),
            None => Ok(()),
        }
    }
}

/// Kinds that share one set of round or three-dimensional axes.
fn family(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "polar" => "polar",
        "smith" => "smith",
        "ternary" => "ternary",
        "radar" => "radar",
        "surface" | "scatter3" | "line3" | "mesh3" | "bar3" | "isosurface" => "scene",
        _ => return None,
    })
}

/// Color of the layer before this one, in place of a new one.
const PREVIOUS: &str = "previous";

/// A plot and the number of automatic colors that it used.
type Counted = (Plot, usize);

struct Builder<'b> {
    options: ChartOptions,
    spec: &'b ChartSpec,
    /// Automatic colors given away so far.
    colors: usize,
    /// Side by side bar layers so far and in total.
    bars: [usize; 2],
}

impl Builder<'_> {
    fn theme(&self) -> &Theme {
        &self.options.theme
    }

    fn build(mut self) -> Outcome<(Vec<Layer<'static>>, ChartOptions)> {
        let mut layers = Vec::new();
        let mut families = BTreeSet::new();
        let specs = &self.spec.layers;
        for spec in specs {
            let args = Args::new(spec);
            let order: Option<i32> = args.get("order")?;
            let side: String = args.or("axis", "left".into())?;
            let turned: bool = args.or("horizontal", false)?;
            let (mut plot, used) = match family(&spec.kind) {
                Some(family) => {
                    if !families.insert(family) {
                        continue;
                    }
                    let own: Vec<_> = specs
                        .iter()
                        .filter(|s| self::family(&s.kind) == Some(family))
                        .map(Args::new)
                        .collect();
                    for args in &own {
                        args.used
                            .borrow_mut()
                            .extend(["order", "axis", "horizontal"]);
                    }
                    let plot = self.family(family, &own)?;
                    own.iter().try_for_each(Args::finish)?;
                    (plot, own.len())
                }
                None => {
                    let built = self.layer(&args)?;
                    args.finish()?;
                    built
                }
            };
            let shares = spec.options.get("color").and_then(Value::as_str) == Some(PREVIOUS);
            self.colors += if shares { 0 } else { used };
            // Bars lay themselves out, because their labels depend on it.
            if turned && spec.kind != "bar" {
                plot = plot.transposed()?;
            }
            plot.configure(&mut self.options);
            for layer in &mut plot.layers {
                layer.order = order.unwrap_or(layer.order);
                layer.secondary = match side.as_str() {
                    "left" => false,
                    "right" => true,
                    _ => return Err(format!("Expected the left or right axis, got {side:?}")),
                };
            }
            layers.extend(plot.layers);
        }
        if let Some(zero_line) = self.spec.zero_line {
            self.options.zero_line = zero_line;
        }
        // Layers of equal order keep their sequence.
        layers.sort_by_key(|l| l.order);
        Ok((layers, self.options))
    }

    fn family(&mut self, family: &str, all: &[Args<'_>]) -> Outcome<Plot> {
        fn curves<'c, const N: usize>(
            all: &[Args<'_>],
            data: &'c [[Vec<f64>; N]],
            theme: &Theme,
            first: usize,
        ) -> Outcome<Vec<Curve<'c, N>>> {
            let curves = all.iter().zip(data).enumerate();
            let curves = curves.map(|(i, (args, data))| {
                Ok(Curve {
                    data: data.each_ref().map(Vec::as_slice),
                    style: args.style(theme, first + i)?,
                    shape: args.or("shape", Shape::Line)?,
                })
            });
            curves.collect()
        }
        let read = |keys| {
            all.iter()
                .map(|a| a.columns(keys))
                .collect::<Outcome<Vec<_>>>()
        };
        let last = |key: &str| -> Outcome<Option<f64>> {
            let values = all.iter().map(|a| a.get(key));
            Ok(values
                .collect::<Outcome<Vec<_>>>()?
                .into_iter()
                .flatten()
                .last())
        };
        let (theme, first) = (self.options.theme.clone(), self.colors);
        match family {
            "polar" => {
                let data = read(["theta", "r"])?;
                science::polar(&curves(all, &data, &theme, first)?, last("limit")?)
            }
            "smith" => {
                let data = read(["re", "im"])?;
                let reference = last("reference")?.unwrap_or(50.);
                engineering::smith(&curves(all, &data, &theme, first)?, reference)
            }
            "ternary" => {
                let data = all.iter().map(|a| a.columns(["a", "b", "c"]));
                let data = data.collect::<Outcome<Vec<_>>>()?;
                let mut names = ["A", "B", "C"].map(String::from);
                for args in all {
                    names = args.or("names", names)?;
                }
                let names = names.each_ref().map(String::as_str);
                science::ternary(&curves(all, &data, &theme, first)?, names)
            }
            "radar" => {
                let mut axes = Vec::new();
                let mut data = Vec::new();
                for (i, args) in all.iter().enumerate() {
                    let own: Vec<String> = args.need("axes")?;
                    if i > 0 && own != axes {
                        return Err("Radar layers need the same axes".into());
                    }
                    axes = own;
                    data.push((args.column("values")?, args.style(&theme, first + i)?));
                }
                let series: Vec<_> = data
                    .iter()
                    .map(|(v, s)| (v.as_slice(), s.clone()))
                    .collect();
                general::radar(&axes, &series, last("limit")?)
            }
            _ => {
                let [azimuth, elevation] = self.spec.camera.unwrap_or_else(|| {
                    let camera = Camera::default();
                    [camera.azimuth, camera.elevation]
                });
                let camera = Camera { azimuth, elevation };
                let names = [&self.spec.x_label, &self.spec.y_label, &self.spec.z_label];
                let mut scene = Scene::new(camera, names.map(Clone::clone))?;
                for (i, args) in all.iter().enumerate() {
                    self.solid(&mut scene, args, first + i)?;
                }
                scene.build()
            }
        }
    }

    fn solid(&self, scene: &mut Scene, args: &Args<'_>, index: usize) -> Outcome<()> {
        let ramp = |key| {
            Ok::<_, String>(
                args.ramp(key)?
                    .unwrap_or(ramp("viridis").unwrap_or_default()),
            )
        };
        let slices = |columns: &[Vec<f64>; 3]| columns.each_ref().map(|c| c.as_slice().to_vec());
        match args.spec.kind.as_str() {
            "surface" => {
                let data = grid(args)?;
                let kind = match args.or("style", String::from("shaded"))?.as_str() {
                    "shaded" => SurfaceStyle::Shaded,
                    "mesh" => SurfaceStyle::Mesh,
                    "wireframe" => SurfaceStyle::Wireframe,
                    other => return Err(format!("Unknown surface style {other:?}")),
                };
                let [x, y, z] = &data;
                let background = self.theme().background;
                let alpha = args.or("alpha", 1.)?;
                scene.surface([x, y, z], kind, &ramp("colors")?, alpha, background)
            }
            "scatter3" => {
                let [x, y, z] = slices(&args.columns(["x", "y", "z"])?);
                let values = args.maybe("values")?;
                let ramp = ramp("colors")?;
                let values = values.as_deref().map(|v| (v, ramp.as_slice()));
                scene.points([&x, &y, &z], values, &args.style(self.theme(), index)?)
            }
            "line3" => {
                let [x, y, z] = args.columns(["x", "y", "z"])?;
                scene.line([&x, &y, &z], &args.style(self.theme(), index)?)
            }
            "mesh3" => {
                let [x, y, z] = args.columns(["x", "y", "z"])?;
                let faces = match triangles(args)? {
                    Some(faces) => faces,
                    None => science::triangulate(&x, &y)?,
                };
                scene.mesh([&x, &y, &z], &faces, args.color("color")?, &ramp("colors")?)
            }
            "bar3" => {
                let [rows, columns]: [Vec<String>; 2] = [args.need("rows")?, args.need("columns")?];
                scene.bars([&columns, &rows], &args.column("z")?, &ramp("colors")?)
            }
            _ => {
                let [x, y, z, values] = args.columns(["x", "y", "z", "values"])?;
                let level = args.need("level")?;
                let style = args.style(self.theme(), index)?;
                scene.isosurface([&x, &y, &z], &values, level, style.color, &style.name)
            }
        }
    }

    /// Everything that shares the Cartesian axes or brings its own.
    fn layer(&mut self, args: &Args<'_>) -> Outcome<Counted> {
        let theme = self.options.theme.clone();
        let index = self.colors;
        let style = || args.style(&theme, index);
        let one = |plot: Plot| Ok((plot, 1));
        let kind = args.spec.kind.as_str();
        match kind {
            "line" | "scatter" => {
                let style = style()?;
                let [x, y] = args.columns(["x", "y"])?;
                let mut plot = error_layers(args, &x, &y, &style)?;
                let own = if kind == "line" {
                    basic::line(x, y, &style, args.or("markers", false)?)?
                } else {
                    let sizes = args.maybe("sizes")?;
                    let values = args.maybe("values")?;
                    let ramp = args.ramp("colors")?;
                    let ramp = ramp.unwrap_or(FieldOptions::default().colors);
                    let limits = args.get("limits")?;
                    let values = values.as_deref().map(|v| (v, ramp.as_slice(), limits));
                    basic::scatter(x, y, sizes.as_deref(), values, &style)?
                };
                plot.layers.extend(own.layers);
                one(plot)
            }
            "area" => {
                let [x, y] = args.columns(["x", "y"])?;
                one(basic::area(x, y, args.or("base", 0.)?, &style()?)?)
            }
            "band" => {
                let [x, low, high] = args.columns(["x", "low", "high"])?;
                one(basic::band(
                    &x,
                    &low,
                    &high,
                    &style()?,
                    args.or("edges", false)?,
                )?)
            }
            "step" => {
                let [x, y] = args.columns(["x", "y"])?;
                let at = match args.or("where", String::from("after"))?.as_str() {
                    "after" => StepAt::After,
                    "before" => StepAt::Before,
                    "middle" => StepAt::Middle,
                    other => return Err(format!("Unknown step position {other:?}")),
                };
                one(basic::step(&x, &y, at, &style()?)?)
            }
            "stem" => {
                let [x, y] = args.columns(["x", "y"])?;
                let mut style = style()?;
                style.width = args.or("width", 1.4)?;
                one(basic::stem(x, y, args.or("base", 0.)?, &style)?)
            }
            "stacked_area" => {
                let x = args.column("x")?;
                let groups = args.groups()?;
                let colors = args.palette(groups.len(), index, &theme)?;
                let plot = basic::stacked_area(&x, &borrow(&groups, &colors), stacking(args)?)?;
                Ok((plot, groups.len()))
            }
            "bar" => self.bar(args),
            "errorbar" => {
                let [x, y] = args.columns(["x", "y"])?;
                let plot = error_layers(args, &x, &y, &style()?)?;
                if plot.layers.is_empty() {
                    return Err("errorbar needs \"x_err\" or \"y_err\"".into());
                }
                one(plot)
            }
            "waterfall" => {
                let colors = match args.get::<[String; 3]>("colors")? {
                    Some(colors) => {
                        let [a, b, c] = colors.map(|c| parse_color(&c));
                        [a?, b?, c?]
                    }
                    None => [[34, 139, 84, 255], [200, 55, 55, 255], theme.color(0)],
                };
                let names: Vec<String> = args.need("names")?;
                let total: String = args.or("total", "Total".into())?;
                one(basic::waterfall(
                    &names,
                    &args.column("values")?,
                    colors,
                    &total,
                )?)
            }
            "fit" => self.fit(args, &style()?),
            "text" | "arrow" | "hline" | "vline" | "hspan" | "vspan" => {
                Ok((annotation(args, &theme)?, 0))
            }
            "kde" => {
                let filled = args.or("filled", true)?;
                one(stats::kde(
                    &args.column("values")?,
                    args.get("bandwidth")?,
                    filled,
                    &style()?,
                )?)
            }
            "ecdf" => one(stats::ecdf(&args.column("values")?, &style()?)?),
            "qq" => one(stats::qq(&args.column("values")?, &style()?)?),
            "strip" | "swarm" | "ridgeline" | "histogram" | "box" | "violin" | "mean"
            | "mean_sd" => self.distribution(args),
            "hist2d" | "hexbin" | "density2d" => {
                let [x, y] = args.columns(["x", "y"])?;
                let ramp = args.ramp("colors")?;
                let ramp = ramp.unwrap_or(FieldOptions::default().colors);
                let plot = match kind {
                    "hist2d" => {
                        let field = FieldOptions {
                            colors: ramp,
                            limits: args.get("limits")?,
                            ..Default::default()
                        };
                        stats::histogram_2d(&x, &y, args.or("bins", [60, 40])?, &field)?
                    }
                    "hexbin" => stats::hexbin(&x, &y, args.or("bins", 30)?, &ramp)?,
                    _ => stats::density_2d(&x, &y, args.or("levels", 8)?, &ramp)?,
                };
                Ok((plot, 0))
            }
            "matrix" | "correlation" => {
                let digits = args.or("digits", Some(2))?;
                let columns: Vec<String>;
                let (rows, z) = if kind == "matrix" {
                    columns = args.need("columns")?;
                    (args.need("rows")?, args.column("z")?)
                } else {
                    let groups = args.groups()?;
                    columns = groups.iter().map(|g| g.0.clone()).collect();
                    let data: Vec<_> = groups.iter().map(|g| g.1.as_slice()).collect();
                    (columns.clone(), stats::correlations(&data)?)
                };
                let mut field = args.field(FieldStyle::Heatmap)?;
                if kind == "correlation" {
                    field.limits = field.limits.or(Some([-1., 1.]));
                    if args.option("colors").is_none() {
                        field.colors = ramp("coolwarm").unwrap_or(field.colors);
                    }
                }
                Ok((stats::matrix(&z, &rows, &columns, digits, &field)?, 0))
            }
            "heatmap" | "contour" => {
                let style = match args.option("levels") {
                    _ if kind == "heatmap" => FieldStyle::Heatmap,
                    Some(Value::Number(count)) => {
                        FieldStyle::Contour(count.as_u64().unwrap_or(0) as usize)
                    }
                    None if !args.spec.columns.contains_key("levels") => FieldStyle::Contour(10),
                    _ => FieldStyle::Levels(args.column("levels")?),
                };
                let [x, y, z] = grid(args)?;
                let field = FieldRequest {
                    x: &x,
                    y: &y,
                    z: &z,
                };
                let field = field.prepare().map_err(|e| e.to_string())?;
                let layer = Layer::field(&field, &args.field(style)?)?;
                Ok((Plot::of(vec![layer]), 0))
            }
            "quiver" | "streamlines" => {
                let mut style = style()?;
                let ramp = args.ramp("colors")?;
                let plot = if kind == "quiver" {
                    style.width = args.or("width", 1.3)?;
                    let [x, y, u, v] = args.columns(["x", "y", "u", "v"])?;
                    let length = args.or("length", 0.07)?;
                    science::quiver([&x, &y], [&u, &v], length, ramp.as_deref(), &style)?
                } else {
                    style.width = args.or("width", 1.3)?;
                    let [x, y, u, v] = args.columns(["x", "y", "u", "v"])?;
                    let field = VectorField {
                        x: &x,
                        y: &y,
                        u: &u,
                        v: &v,
                    };
                    science::streamlines(&field, args.or("density", 1.)?, ramp.as_deref(), &style)?
                };
                one(plot)
            }
            "tricontour" => {
                let [x, y, z] = args.columns(["x", "y", "z"])?;
                let ramp = args.ramp("colors")?;
                let ramp = ramp.unwrap_or(FieldOptions::default().colors);
                let levels = args.or("levels", 10)?;
                let mesh = args.or("mesh", false)?;
                let faces = triangles(args)?;
                let plot =
                    science::tricontour([&x, &y, &z], faces.as_deref(), levels, &ramp, mesh)?;
                Ok((plot, 0))
            }
            "trimesh" => {
                let mut style = style()?;
                style.width = args.or("width", 0.9)?;
                let [x, y] = args.columns(["x", "y"])?;
                one(science::trimesh(
                    &x,
                    &y,
                    triangles(args)?.as_deref(),
                    &style,
                )?)
            }
            "spectrogram" => {
                let mut field = args.field(FieldStyle::Heatmap)?;
                if args.option("colors").is_none() {
                    field.colors = ramp("magma").unwrap_or(field.colors);
                }
                let window = args.or("window", 256)?;
                let signal = args.column("values")?;
                let plot = science::spectrogram(&signal, args.or("rate", 1.)?, window, &field)?;
                Ok((plot, 0))
            }
            "cascade" => {
                let x = args.column("x")?;
                let groups = args.groups()?;
                let colors = args.palette(groups.len(), index, &theme)?;
                let shift = args.or("shift", [0., 0.])?;
                let width = args.or("width", 1.4)?;
                let curves = borrow(&groups, &colors);
                let plot = science::cascade(&x, &curves, shift, theme.background, width)?;
                Ok((plot, groups.len()))
            }
            "nyquist" | "bode_gain" | "bode_phase" => {
                let style = style()?;
                let plot = if kind == "nyquist" {
                    let [re, im] = args.columns(["re", "im"])?;
                    engineering::nyquist(&re, &im, &style)?
                } else {
                    let [omega, re, im] = args.columns(["omega", "re", "im"])?;
                    let [gain, phase] = engineering::bode(&omega, &re, &im, &style)?;
                    if kind == "bode_gain" {
                        gain
                    } else {
                        phase
                    }
                };
                one(plot)
            }
            "windrose" => {
                let limits = args.maybe("limits")?.unwrap_or(vec![2., 4., 6., 8., 10.]);
                let ramp = args.ramp("colors")?.or(ramp("viridis")).unwrap_or_default();
                let count = limits.len() + 1;
                let colors = (0..count).map(|i| {
                    let position = i as f64 / (count - 1).max(1) as f64;
                    let [r, g, b] = crate::field::sample(&ramp, position);
                    [r, g, b, 255]
                });
                let colors: Vec<_> = colors.collect();
                let [direction, speed] = args.columns(["direction", "speed"])?;
                let sectors = args.or("sectors", 16)?;
                Ok((
                    engineering::wind_rose(&direction, &speed, sectors, &limits, &colors)?,
                    0,
                ))
            }
            "pie" | "treemap" => {
                let names: Vec<String> = args.need("names")?;
                let values = args.column("values")?;
                let colors = args.palette(values.len(), 0, &theme)?;
                let plot = if kind == "pie" {
                    let legend = args.or("legend", false)?;
                    general::pie(&names, &values, &colors, args.or("hole", 0.)?, legend)?
                } else {
                    general::treemap(&names, &values, &colors)?
                };
                Ok((plot, 0))
            }
            "sunburst" => {
                let names: Vec<String> = args.need("names")?;
                let parents: Vec<Option<usize>> = args.need("parents")?;
                let values = args.column("values")?;
                Ok((general::sunburst(&names, &parents, &values, &theme)?, 0))
            }
            "sankey" => {
                let names: Vec<String> = args.need("names")?;
                let links: Vec<[usize; 2]> = args.need("links")?;
                let values = args.column("values")?;
                if links.len() != values.len() {
                    return Err("Expected one value per link".into());
                }
                let flows = links.iter().zip(&values);
                let flows: Vec<_> = flows
                    .map(|(&[from, to], &value)| general::Flow { from, to, value })
                    .collect();
                let colors = args.palette(names.len(), 0, &theme)?;
                Ok((general::sankey(&names, &flows, &colors)?, 0))
            }
            "candlestick" => {
                let [x, open, high, low, close] =
                    args.columns(["x", "open", "high", "low", "close"])?;
                let up = args.color("up")?.unwrap_or([34, 139, 84, 255]);
                let down = args.color("down")?.unwrap_or([200, 55, 55, 255]);
                let plot = general::candles(&x, [&open, &high, &low, &close], [up, down])?;
                Ok((plot, 0))
            }
            "gantt" => {
                let names: Vec<String> = args.need("names")?;
                let [start, end] = args.columns(["start", "end"])?;
                let colors = args.palette(names.len(), 0, &theme)?;
                let links = args.or("links", Vec::new())?;
                Ok((general::gantt(&names, &start, &end, &colors, &links)?, 0))
            }
            "dendrogram" => {
                let linkage = match args.or("linkage", String::from("ward"))?.as_str() {
                    "single" => general::Linkage::Single,
                    "complete" => general::Linkage::Complete,
                    "average" => general::Linkage::Average,
                    "ward" => general::Linkage::Ward,
                    other => return Err(format!("Unknown linkage {other:?}")),
                };
                let names: Vec<String> = args.need("names")?;
                let values = args.column("values")?;
                let width = values.len() / names.len().max(1);
                if width * names.len() != values.len() {
                    return Err("Expected one name per row".into());
                }
                let merges = general::cluster(&values, width, linkage)?;
                let cut = args.get("cut")?;
                Ok((general::dendrogram(&merges, &names, cut, &theme)?, 0))
            }
            "network" => {
                let names: Vec<String> = args.need("names")?;
                let links: Vec<[usize; 2]> = args.need("links")?;
                let mut style = style()?;
                style.marker.diameter = args.or("marker_size", 14.)?;
                let colors = match args.option("colors") {
                    Some(_) => args.palette(names.len(), 0, &theme)?,
                    None => vec![style.color; names.len()],
                };
                let [weights, sizes] = [args.maybe("weights")?, args.maybe("sizes")?];
                one(general::network(
                    &names,
                    &links,
                    weights.as_deref(),
                    sizes.as_deref(),
                    &colors,
                    args.or("directed", false)?,
                    style.marker,
                )?)
            }
            "gauge" => {
                let value: f64 = args.need("value")?;
                let limits = args.or("limits", [0., 100.])?;
                let bands: Vec<(f64, String)> = args.or("bands", Vec::new())?;
                let bands = bands.iter().map(|(to, c)| Ok((*to, parse_color(c)?)));
                let mut bands = bands.collect::<Outcome<Vec<_>>>()?;
                if bands.is_empty() {
                    bands = vec![(value, theme.color(0)), (limits[1], theme.grid)];
                }
                let text = args.or("text", format!("{value}"))?;
                Ok((general::gauge(value, limits, &bands, &text, theme.ink)?, 0))
            }
            _ => Err(format!("Unknown layer kind {kind:?}")),
        }
    }

    fn scales(&self) -> [AxisScale; 2] {
        [self.options.x_axis.scale, self.options.y_axis.scale]
    }

    fn bar(&mut self, args: &Args<'_>) -> Outcome<Counted> {
        let theme = self.theme().clone();
        let names: Option<Vec<String>> = args.get("categories")?;
        let single = args.maybe("y")?;
        let groups = match &single {
            Some(y) => vec![(args.or("name", String::new())?, y.clone())],
            None => args.groups()?,
        };
        let positions = args
            .maybe("x")?
            .unwrap_or_else(|| (0..groups[0].1.len()).map(|i| i as f64).collect());
        let mut colors = args.palette(groups.len(), self.colors, &theme)?;
        if let Some(color) = args.color("color")? {
            colors.fill(color);
        }
        let alpha = args.or("alpha", 1.)?;
        colors.iter_mut().for_each(|c| *c = with_alpha(*c, alpha));
        let stacking = stacking(args)?;
        let horizontal = args.or("horizontal", false)?;
        let options = BarOptions {
            stacking,
            horizontal,
            width: args.or("bar_width", 0.8)?,
            values: args.or("labels", false)?,
            // Separate calls share the room as if they were one.
            slot: single.is_some().then_some(self.bars),
        };
        let mut errors = vec![args.maybe("y_err")?];
        errors.resize(groups.len(), None);
        let errors: Vec<_> = errors.iter().map(Option::as_deref).collect();
        let mut plot = basic::bars(&positions, &borrow(&groups, &colors), &errors, options)?;
        self.bars[0] += usize::from(single.is_some());
        if let Some(names) = names {
            if names.len() != positions.len() {
                return Err("Expected one category per bar".into());
            }
            plot.categories[usize::from(horizontal)] = Some(names);
        }
        Ok((plot, groups.len()))
    }

    fn distribution(&self, args: &Args<'_>) -> Outcome<Counted> {
        let theme = self.theme();
        let groups = args.groups()?;
        // Groups on their own positions start with the first color.
        let colors = args.palette(groups.len(), self.colors, theme)?;
        let samples = borrow(&groups, &colors);
        let mut marker = args.style(theme, 0)?.marker;
        marker.diameter = args.or("marker_size", 5.)?;
        let plot = match args.spec.kind.as_str() {
            "strip" => stats::strip(&samples, args.or("jitter", 0.35)?, marker)?,
            "swarm" => stats::swarm(&samples, marker)?,
            "ridgeline" => stats::ridgeline(&samples, args.or("overlap", 1.6)?)?,
            "histogram" => {
                let turned = args.or("horizontal", false)?;
                let scale = self.scales()[usize::from(turned)];
                accept(&groups, scale)?;
                let bins = stats::Bins {
                    count: args.get("bins")?,
                    range: args.get("range")?,
                    density: args.or("density", false)?,
                    cumulative: args.or("cumulative", false)?,
                    outline: args.or("outline", false)?,
                };
                stats::histogram(&samples, bins, scale)?
            }
            kind => {
                let scales = self.scales();
                accept(&groups, scales[1])?;
                let kind = match kind {
                    "box" => PlotKind::Box,
                    "violin" => PlotKind::Violin,
                    "mean" => PlotKind::MeanBar,
                    _ => PlotKind::MeanSd,
                };
                let entries: Vec<_> = groups
                    .iter()
                    .map(|(name, values)| SeriesEntry {
                        id: name,
                        name,
                        y: values,
                        ..Default::default()
                    })
                    .collect();
                let config = PlotConfig {
                    kind,
                    scales: [AxisScale::Linear, scales[1]],
                    missing: MissingData::Gap,
                    ..Default::default()
                };
                let request = PlotRequest {
                    config,
                    entries: &entries,
                };
                let prepared = request.prepare().map_err(|e| e.to_string())?;
                stats::from_core(&prepared, &colors, &Style::themed(theme, 0))?
            }
        };
        Ok((plot, groups.len()))
    }

    fn fit(&self, args: &Args<'_>, style: &Style) -> Outcome<Counted> {
        let [x, y] = args.columns(["x", "y"])?;
        let scales = self.scales();
        for (values, scale) in [(&x, scales[0]), (&y, scales[1])] {
            if values.iter().any(|v| v.is_finite() && !scale.accepts(*v)) {
                return Err(OUTSIDE.into());
            }
        }
        let mut xs = x
            .iter()
            .zip(&y)
            .filter(|(x, y)| x.is_finite() && y.is_finite());
        let first = xs.next().map(|p| p.0);
        if xs.all(|(x, _)| Some(x) == first) {
            return Err("A fit needs at least two different x values".into());
        }
        let model = match args.or("model", String::from("linear"))?.as_str() {
            "linear" => FitModel::Linear,
            "quadratic" => FitModel::Quadratic,
            "cubic" => FitModel::Cubic,
            "exponential" => FitModel::Exponential,
            "power" => FitModel::Power,
            "boltzmann" => FitModel::Boltzmann,
            "arrhenius" => {
                let (scale, offset) = match args.or("unit", String::from("K"))?.as_str() {
                    "K" => (1., 0.),
                    "C" | "°C" => (1., 273.15),
                    other => return Err(format!("Expected the unit K or C, got {other:?}")),
                };
                FitModel::Arrhenius(KelvinAffine::new(scale, offset).map_err(|e| e.to_string())?)
            }
            other => return Err(format!("Unknown fit model {other:?}")),
        };
        let interval = args.or("interval", false)?;
        let log = scales[0] == AxisScale::Log10;
        let mut style = style.clone();
        let (mut plot, summary) = science::fit(&x, &y, model, log, interval, &style)?;
        if args.or("equation", false)? {
            if let Some(line) = plot.layers.last_mut() {
                style.name = if style.name.is_empty() {
                    summary
                } else {
                    format!("{}: {summary}", style.name)
                };
                line.name = Some(style.name);
            }
        }
        Ok((plot, 1))
    }
}

const OUTSIDE: &str = "The data has zero or negative values, which a log axis cannot show. Use \"symlog\" or remove them";

/// Leaving finite observations out would change the statistics.
fn accept(groups: &[(String, Vec<f64>)], scale: AxisScale) -> Outcome<()> {
    let mut values = groups.iter().flat_map(|g| &g.1);
    if values.any(|v| v.is_finite() && !scale.accepts(*v)) {
        return Err(OUTSIDE.into());
    }
    Ok(())
}

fn borrow<'g>(groups: &'g [(String, Vec<f64>)], colors: &[Rgba]) -> Vec<basic::Group<'g>> {
    let groups = groups.iter().zip(colors);
    groups
        .map(|((name, values), color)| (name.as_str(), values.as_slice(), *color))
        .collect()
}

fn stacking(args: &Args<'_>) -> Outcome<Stacking> {
    let default = if args.spec.kind == "bar" {
        "group"
    } else {
        "stack"
    };
    Ok(match args.or("mode", String::from(default))?.as_str() {
        "group" if args.spec.kind == "bar" => Stacking::Grouped,
        "stack" => Stacking::Stacked,
        "percent" => Stacking::Percent,
        "stream" if args.spec.kind != "bar" => Stacking::Stream,
        other => return Err(format!("Unknown stacking mode {other:?}")),
    })
}

/// X, Y and Z of a grid. Missing axes count from zero.
fn grid(args: &Args<'_>) -> Outcome<[Vec<f64>; 3]> {
    let z = args.column("z")?;
    let shape: Option<[usize; 2]> = args.get("shape")?;
    let [mut x, mut y] = [args.maybe("x")?, args.maybe("y")?];
    let [rows, columns] = match (shape, &x, &y) {
        (Some(shape), ..) => shape,
        (None, Some(x), Some(y)) => [y.len(), x.len()],
        _ => return Err(format!("{} needs \"shape\" or both axes", args.spec.kind)),
    };
    if rows.checked_mul(columns) != Some(z.len()) {
        return Err(format!(
            "z has {} values but its shape is {rows} by {columns}",
            z.len()
        ));
    }
    for (axis, count, name, side) in [
        (&mut x, columns, "x", "columns"),
        (&mut y, rows, "y", "rows"),
    ] {
        let axis = axis.get_or_insert_with(|| (0..count).map(|i| i as f64).collect());
        if axis.len() != count {
            return Err(format!(
                "{name} has {} values but z has {count} {side}",
                axis.len()
            ));
        }
    }
    Ok([x.unwrap_or_default(), y.unwrap_or_default(), z])
}

fn triangles(args: &Args<'_>) -> Outcome<Option<Vec<[usize; 3]>>> {
    let Some(flat) = args.maybe("triangles")? else {
        return Ok(None);
    };
    let whole = |v: &f64| *v >= 0. && v.fract() == 0. && *v < 1e15;
    let (triples, []) = flat.as_chunks::<3>() else {
        return Err("Expected three corners per triangle".into());
    };
    if !flat.iter().all(whole) {
        return Err("Expected triangles as point numbers from zero".into());
    }
    Ok(Some(
        triples.iter().map(|t| t.map(|v| v as usize)).collect(),
    ))
}

/// Error bars from `x_err` and `y_err`, below the samples.
fn error_layers(args: &Args<'_>, x: &[f64], y: &[f64], style: &Style) -> Outcome<Plot> {
    let mut plot = Plot::default();
    let style = Style {
        name: String::new(),
        dash: None,
        ..style.clone()
    };
    for (axis, key) in ["x_err", "y_err"].into_iter().enumerate() {
        if let Some(size) = args.maybe(key)? {
            if size.iter().any(|v| *v < 0.) {
                return Err(format!("Expected {key} of zero or more"));
            }
            let own = basic::errors(x, y, axis, &size, &size, &style)?;
            plot.layers.extend(own.layers);
        }
    }
    Ok(plot)
}

fn annotation(args: &Args<'_>, theme: &Theme) -> Outcome<Plot> {
    let kind = args.spec.kind.as_str();
    let name: String = args.or("name", String::new())?;
    let color = args.color("color")?.unwrap_or(theme.ink);
    let color = with_alpha(color, args.or("alpha", 1.)?);
    let label = |text: String, at: [f64; 2]| -> Outcome<Label> {
        Ok(Label {
            fraction: args.or("fraction", false)?,
            size: args.get("size")?,
            color: Some(color),
            anchor: args.or("anchor", [0.5, 0.5])?,
            rotation: args.or("rotation", 0.)?,
            offset: args.or("offset", [0., 0.])?,
            background: args.color("background")?,
            ..Label::new(text, at)
        })
    };
    let layer = match kind {
        "text" => {
            let label = label(args.need("text")?, args.need("at")?)?;
            // Notes do not move the axes.
            Layer::new(vec![Mark::Text(label)])
        }
        "arrow" => {
            let [from, to]: [[f64; 2]; 2] = [args.need("from")?, args.need("to")?];
            let mut marks = vec![Mark::Segments {
                lines: vec![[from, to]],
                pen: Pen::new(color, args.or("width", 1.4)?).dashed(args.dash()?),
                colors: None,
                arrow: Some(Arrow::new(args.or("head", 9.)?)),
            }];
            if let Some(text) = args.get::<String>("text")? {
                let mut label = label(text, from)?;
                if args.option("anchor").is_none() {
                    // The text sits at the tail, away from the tip.
                    label.anchor = [0.5, if to[1] > from[1] { 0. } else { 1. }];
                }
                marks.push(Mark::Text(label));
            }
            Layer::new(marks)
        }
        "hline" | "vline" => Layer::new(vec![Mark::Rule {
            axis: usize::from(kind == "hline"),
            value: args.need("at")?,
            pen: Pen::new(color, args.or("width", 1.4)?).dashed(args.dash()?),
            text: args.get("text")?,
        }])
        .named(name),
        _ => {
            let color = args.color("color")?.unwrap_or(theme.color(0));
            Layer::new(vec![Mark::Span {
                axis: usize::from(kind == "hspan"),
                range: [args.need("from")?, args.need("to")?],
                color: with_alpha(color, args.or("alpha", 0.18)?),
            }])
            .named(name)
            .ordered(-15)
        }
    };
    Ok(Plot::of(vec![layer]))
}

impl ChartSpec {
    /// Read a chart from JSON.
    pub fn parse(json: &str) -> Outcome<Self> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    /// Replace every `{"$column": n}` by column `n`.
    pub fn attach(&mut self, columns: &[Arc<[f64]>]) -> Outcome<()> {
        for layer in &mut self.layers {
            layer.attach(columns)?;
        }
        for inset in &mut self.insets {
            inset.chart.attach(columns)?;
        }
        Ok(())
    }

    fn options(&self) -> Outcome<ChartOptions> {
        let [width, height] = self.size.unwrap_or([960, 600]);
        let base = ChartOptions::themed(parse_theme(&self.theme)?);
        Ok(ChartOptions {
            width,
            height,
            title: self.title.clone(),
            x_label: self.x_label.clone(),
            y_label: self.y_label.clone(),
            y2_label: self.y2_label.clone(),
            colorbar_label: self.colorbar_label.clone(),
            legend_position: self.legend,
            grid: self.grid.unwrap_or(true),
            minor_grid: self.minor_grid,
            zero_line: self.zero_line.unwrap_or(base.zero_line),
            axes: self.axes.unwrap_or(true),
            equal_aspect: self.equal,
            x_axis: self.x.clone(),
            y_axis: self.y.clone(),
            y2_axis: self.y2.clone(),
            ..base
        })
    }

    /// The layers and options of the chart, for changes in Rust before
    /// [`Chart::from_layers`].
    pub fn build(&self) -> Outcome<(Vec<Layer<'static>>, ChartOptions)> {
        let shared = |l: &&LayerSpec| {
            l.kind == "bar"
                && !l.columns.contains_key("values.0")
                && !l.options.contains_key("values")
        };
        let builder = Builder {
            options: self.options()?,
            spec: self,
            colors: 0,
            bars: [0, self.layers.iter().filter(shared).count()],
        };
        builder.build()
    }

    pub fn chart<'f>(&self, font: &'f [u8]) -> Outcome<Chart<'f>> {
        let (layers, options) = self.build()?;
        Ok(Chart::from_layers(layers, font, &options)?)
    }

    /// The chart and its insets with their pixels on the chart.
    fn placed<'f>(&self, font: &'f [u8], [x, y, w, h]: [u32; 4]) -> Outcome<Vec<Placed<'f>>> {
        let mut own = self.clone();
        own.size = Some([w, h]);
        let mut placed = vec![(own.chart(font)?, [x, y, w, h])];
        for inset in &self.insets {
            let [left, top, width, height] = inset.at;
            let inside = [left, top, width, height].iter().all(|v| *v >= 0.);
            if !inside || left + width > 1. + 1e-9 || top + height > 1. + 1e-9 {
                return Err("Expected an inset inside its chart".into());
            }
            let place = |part: f64, size: u32| (part * f64::from(size)).round() as u32;
            let cell = [
                x + place(left, w),
                y + place(top, h),
                place(width, w),
                place(height, h),
            ];
            placed.extend(inset.chart.placed(font, cell)?);
        }
        Ok(placed)
    }
}

type Placed<'f> = (Chart<'f>, [u32; 4]);

impl PageSpec {
    /// Read a page, or a single chart as a page of its size.
    pub fn parse(json: &str) -> Outcome<Self> {
        let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if value.get("charts").is_some() {
            return Self::deserialize(value).map_err(|e| e.to_string());
        }
        ChartSpec::deserialize(value)
            .map(Self::from)
            .map_err(|e| e.to_string())
    }

    /// Read a page with binary columns: the length of the JSON as a 32-bit
    /// little-endian number, the JSON `{"page": …, "columns": [lengths]}`,
    /// zeros up to a multiple of 8 bytes, then the columns as 64-bit
    /// little-endian numbers.
    pub fn from_bytes(bytes: &[u8]) -> Outcome<Self> {
        #[derive(Deserialize)]
        struct Header {
            page: Value,
            columns: Vec<usize>,
        }
        const BROKEN: &str = "The chart data is incomplete";
        let (length, rest) = bytes.split_first_chunk::<4>().ok_or(BROKEN)?;
        let length = u32::from_le_bytes(*length) as usize;
        let header = rest.get(..length).ok_or(BROKEN)?;
        let header: Header = serde_json::from_slice(header).map_err(|e| e.to_string())?;
        let mut data = bytes.get((4 + length).next_multiple_of(8)..).unwrap_or(&[]);
        let mut columns = Vec::with_capacity(header.columns.len());
        for count in header.columns {
            let size = count.checked_mul(8).ok_or(BROKEN)?;
            let (column, rest) = data.split_at_checked(size).ok_or(BROKEN)?;
            let numbers = column.as_chunks::<8>().0.iter();
            columns.push(numbers.map(|b| f64::from_le_bytes(*b)).collect());
            data = rest;
        }
        let mut page = Self::parse(&header.page.to_string())?;
        page.attach(&columns)?;
        Ok(page)
    }

    /// Replace every `{"$column": n}` by column `n`.
    pub fn attach(&mut self, columns: &[Arc<[f64]>]) -> Outcome<()> {
        let mut charts = self.charts.iter_mut();
        charts.try_for_each(|chart| chart.attach(columns))
    }

    pub fn page_size(&self) -> [u32; 2] {
        self.size.unwrap_or([1200, 800])
    }

    /// Lay out and prepare every chart.
    pub fn prepare<'f>(&self, font: &'f [u8]) -> Outcome<Panels<'f>> {
        let count = self.charts.len();
        if count == 0 {
            return Err("Expected at least one chart".into());
        }
        let columns = self.columns.unwrap_or(2).min(count);
        if columns == 0 {
            return Err("Expected at least one column".into());
        }
        let cells = self.charts.iter().enumerate();
        let cells: Vec<_> = cells
            .map(|(i, c)| c.cell.unwrap_or([i % columns, i / columns, 1, 1]))
            .collect();
        let size = self.page_size();
        let mut edges = [Vec::new(), Vec::new()];
        for (axis, given) in [&self.widths, &self.heights].into_iter().enumerate() {
            let needed = cells.iter().map(|c| c[axis] + c[axis + 2]).max();
            let needed = needed.unwrap_or(1);
            let parts = given.clone().unwrap_or_else(|| vec![1.; needed]);
            if parts.len() != needed || !parts.iter().all(|p| p.is_finite() && *p > 0.) {
                return Err(format!(
                    "Expected {needed} positive relative sizes for the page"
                ));
            }
            let total: f64 = parts.iter().sum();
            let mut sum = 0.;
            edges[axis].push(0);
            for part in &parts {
                sum += part;
                edges[axis].push((sum / total * f64::from(size[axis])).round() as u32);
            }
        }
        let mut placed = Vec::new();
        for (chart, [c, r, w, h]) in self.charts.iter().zip(cells) {
            if w == 0 || h == 0 {
                return Err("Expected cells of at least one column and row".into());
            }
            let [x0, x1, y0, y1] = [edges[0][c], edges[0][c + w], edges[1][r], edges[1][r + h]];
            placed.extend(chart.placed(font, [x0, y0, x1 - x0, y1 - y0])?);
        }
        let background = parse_theme(&self.charts[0].theme)?.background;
        Ok(Panels::placed(placed, size, background)?)
    }
}

impl From<ChartSpec> for PageSpec {
    fn from(chart: ChartSpec) -> Self {
        Self {
            size: Some(chart.size.unwrap_or([960, 600])),
            charts: vec![chart],
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SANS;

    fn draw(json: &str) -> Outcome<Vec<u8>> {
        let page = PageSpec::parse(json)?;
        let mut svg = Vec::new();
        let panels = page.prepare(SANS)?;
        panels.write_svg(&mut svg).map_err(|e| e.to_string())?;
        panels.render(1.)?;
        Ok(svg)
    }

    #[test]
    fn mistakes_are_named() {
        for (json, message) in [
            (r#"{"layers":[{"kind":"lines"}]}"#, "Unknown layer kind"),
            (r#"{"layers":[{"kind":"line","x":[1,2]}]}"#, r#"needs "y""#),
            (
                r#"{"layers":[{"kind":"line","x":[1,2],"y":[1,2],"colour":"\u0023fff"}]}"#,
                "does not accept",
            ),
            (r#"{"titel":"a"}"#, "titel"),
            (r#"{"theme":"darkest","layers":[]}"#, "Unknown theme"),
            (r#"{"charts":[]}"#, "at least one chart"),
            (
                r#"{"layers":[{"kind":"radar","axes":["a","b","c"],"values":[1,2,3]},{"kind":"radar","axes":["a","b","d"],"values":[1,2,3]}]}"#,
                "same axes",
            ),
        ] {
            let error = draw(json).unwrap_err();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn colors_themes_and_categories_apply() {
        assert_eq!(parse_color("#fff"), Ok([255; 4]));
        assert_eq!(parse_color("#11223344"), Ok([17, 34, 51, 68]));
        assert!(["red", "#12", "#+12345", "#gggggg"]
            .iter()
            .all(|c| parse_color(c).is_err()));
        let json = r##"{"theme":{"base":"dark","ink":"#ff0000","tick_size":12},"layers":[
            {"kind":"bar","y":[1,2],"categories":["a","b"]},
            {"kind":"bar","y":[2,1],"axis":"right"}]}"##;
        let (layers, options) = ChartSpec::parse(json).unwrap().build().unwrap();
        assert_eq!(options.theme.ink, [255, 0, 0, 255]);
        assert_eq!(options.background, Theme::named("dark").unwrap().background);
        assert_eq!(options.x_axis.categories.unwrap(), ["a", "b"]);
        assert!(layers[1].secondary && !layers[0].secondary);
        // Two calls stand side by side.
        let left = |layer: &Layer<'_>| match &layer.marks[0] {
            Mark::Polygons(bars) => bars[0].rings[0][0][0],
            _ => panic!(),
        };
        assert!((left(&layers[1]) - left(&layers[0]) - 0.4).abs() < 1e-12);
    }

    #[test]
    fn binary_columns_match_json_and_can_grow() {
        let header = r#"{"page":{"layers":[{"kind":"line","x":{"$column":0},"y":{"$column":1}}]},"columns":[3,3]}"#;
        let mut bytes = (header.len() as u32).to_le_bytes().to_vec();
        bytes.extend(header.as_bytes());
        bytes.resize(bytes.len().next_multiple_of(8), 0);
        for v in [0., 1., 2., 5., f64::NAN, 7.] {
            bytes.extend(f64::to_le_bytes(v));
        }
        let mut page = PageSpec::from_bytes(&bytes).unwrap();
        let line = &mut page.charts[0].layers[0];
        assert_eq!(&line.columns["x"][..], [0., 1., 2.]);
        line.append(&[("x", &[3.]), ("y", &[8.])], Some(2)).unwrap();
        assert_eq!(&line.columns["y"][..], [7., 8.]);
        assert!(line.append(&[("z", &[3.])], None).is_err());
        assert!(PageSpec::from_bytes(&bytes[..bytes.len() - 8]).is_err());
        assert!(PageSpec::from_bytes(&[1, 2]).is_err());
        let json = r#"{"layers":[{"kind":"line","x":[0,1],"y":[0,1]}]}"#;
        let mut chart = ChartSpec::parse(json).unwrap();
        chart.layers[0]
            .append(&[("x", &[2.]), ("y", &[4.])], None)
            .unwrap();
        assert_eq!(&chart.layers[0].columns["y"][..], [0., 1., 4.]);
    }
}
