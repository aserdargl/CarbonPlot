//! Distributions, densities and relations between variables.
use super::{basic, finite, linspace, same_length, sorted, Built, Noise, Plot, Style};
use crate::{
    layer::{with_alpha, ColorScale, Label, Layer, Mark, Pen, Polygon, Rgba},
    FieldOptions, FieldStyle, MarkerStyle,
};
use carbonplot_core::{
    distribution::percentile,
    field::FieldRequest,
    main_plot::{AxisScale, PlotResult, SeriesGeometry},
};

const EMPTY: &str = "Expected at least one finite value";

/// Smallest and largest value of a sorted, nonempty column.
fn ends(sorted: &[f64]) -> [f64; 2] {
    [sorted[0], sorted[sorted.len() - 1]]
}

fn deviation(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    (squares / (n - 1.).max(1.)).sqrt()
}

/// Silverman's rule, or a tenth of the magnitude for constant data.
fn bandwidth(sorted: &[f64]) -> f64 {
    let spread = (percentile(sorted, 0.75) - percentile(sorted, 0.25)) / 1.34;
    let sd = deviation(sorted);
    let width = if spread > 0. { sd.min(spread) } else { sd };
    if width > 0. {
        0.9 * width * (sorted.len() as f64).powf(-0.2)
    } else {
        sorted[0].abs().max(1.) * 0.1
    }
}

/// Gaussian kernel density at `count` positions.
pub fn density(values: &[f64], width: Option<f64>, count: usize) -> Result<[Vec<f64>; 2], String> {
    let values = sorted(values);
    if values.is_empty() {
        return Err(EMPTY.into());
    }
    let width = width.unwrap_or_else(|| bandwidth(&values));
    if !(width.is_finite() && width > 0.) {
        return Err("Expected a positive bandwidth".into());
    }
    let [low, high] = ends(&values);
    let xs: Vec<_> = linspace(low - 3. * width, high + 3. * width, count).collect();
    let norm = 1. / (values.len() as f64 * width * std::f64::consts::TAU.sqrt());
    let ys = xs.iter().map(|x| {
        // Kernels farther than six bandwidths add nothing visible.
        let from = values.partition_point(|v| *v < x - 6. * width);
        let to = values.partition_point(|v| *v <= x + 6. * width);
        let kernel = |v: &f64| (-0.5 * ((x - v) / width).powi(2)).exp();
        norm * values[from..to].iter().map(kernel).sum::<f64>()
    });
    let ys = ys.collect();
    Ok([xs, ys])
}

pub fn kde(values: &[f64], width: Option<f64>, filled: bool, style: &Style) -> Built {
    let [x, y] = density(values, width, 256)?;
    let mut plot = if filled {
        basic::area(x, y, 0., style)?
    } else {
        basic::line(x, y, style, false)?
    };
    plot.layers[0].padding = [0., 0., 0., 0.05];
    plot.labels[1] = Some("Density".into());
    Ok(plot)
}

/// Share of observations at or below each value.
pub fn ecdf(values: &[f64], style: &Style) -> Built {
    let values = sorted(values);
    if values.is_empty() {
        return Err(EMPTY.into());
    }
    let n = values.len() as f64;
    let mut x = vec![values[0]];
    let mut y = vec![0.];
    for (i, v) in values.iter().enumerate() {
        x.push(*v);
        y.push((i + 1) as f64 / n);
    }
    let mut plot = basic::step(&x, &y, basic::StepAt::After, style)?;
    plot.layers[0].padding = [0.02, 0.02, 0., 0.02];
    plot.labels[1] = Some("Cumulative share".into());
    Ok(plot)
}

/// Inverse of the standard normal distribution function (Acklam).
pub fn normal_quantile(p: f64) -> f64 {
    const A: [f64; 6] = [
        -39.696_830_286_653_76,
        220.946_098_424_520_5,
        -275.928_510_446_968_7,
        138.357_751_867_269,
        -30.664_798_066_147_16,
        2.506_628_277_459_239,
    ];
    const B: [f64; 5] = [
        -54.476_098_798_224_06,
        161.585_836_858_040_9,
        -155.698_979_859_886_6,
        66.801_311_887_719_72,
        -13.280_681_552_885_72,
    ];
    const C: [f64; 6] = [
        -0.007_784_894_002_430_293,
        -0.322_396_458_041_136_5,
        -2.400_758_277_161_838,
        -2.549_732_539_343_734,
        4.374_664_141_464_968,
        2.938_163_982_698_783,
    ];
    const D: [f64; 4] = [
        0.007_784_695_709_041_462,
        0.322_467_129_070_039_8,
        2.445_134_137_142_996,
        3.754_408_661_907_416,
    ];
    let horner = |c: &[f64], x: f64| c.iter().fold(0., |sum, c| sum * x + c);
    if p <= 0. || p >= 1. {
        return if p <= 0. {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let tail = |p: f64| {
        let q = (-2. * p.ln()).sqrt();
        horner(&C, q) / (horner(&D, q) * q + 1.)
    };
    if p < 0.024_25 {
        tail(p)
    } else if p > 1. - 0.024_25 {
        -tail(1. - p)
    } else {
        let q = p - 0.5;
        let r = q * q;
        horner(&A, r) * q / (horner(&B, r) * r + 1.)
    }
}

/// Observations against normal quantiles with a line through the quartiles.
pub fn qq(values: &[f64], style: &Style) -> Built {
    let values = sorted(values);
    if values.len() < 2 {
        return Err("Expected at least two finite values".into());
    }
    let n = values.len() as f64;
    let quantile = |i: usize| normal_quantile((i as f64 + 0.5) / n);
    let x: Vec<_> = (0..values.len()).map(quantile).collect();
    let [q1, q3] = [0.25, 0.75].map(|p| percentile(&values, p));
    let slope = (q3 - q1) / (2. * normal_quantile(0.75));
    let middle = (q1 + q3) / 2.;
    let line_x = vec![x[0], x[x.len() - 1]];
    let line_y = line_x
        .iter()
        .map(|x| middle + slope * x)
        .collect::<Vec<_>>();
    let pen = Pen::new([100, 110, 125, 255], 1.4).dashed(super::dash_pattern("dashed").flatten());
    let reference = Layer::line(line_x, line_y, pen).ordered(-1);
    let points = Layer::markers(x, values, style.marker, style.color).named(&style.name);
    Ok(Plot {
        labels: [
            Some("Normal quantile".into()),
            Some("Observed value".into()),
        ],
        ..Plot::of(vec![reference, points])
    })
}

/// Named observations with a color.
pub type Sample<'g> = (&'g str, &'g [f64], Rgba);

fn categorical(layers: Vec<Layer<'static>>, samples: &[Sample<'_>]) -> Built {
    if layers.is_empty() {
        return Err("Expected at least one group".into());
    }
    let names = samples.iter().map(|s| s.0.to_owned()).collect();
    Ok(Plot {
        categories: [Some(names), None],
        ..Plot::of(layers)
    })
}

/// Every observation as a point, scattered sideways at random.
pub fn strip(samples: &[Sample<'_>], jitter: f64, marker: MarkerStyle) -> Built {
    let mut noise = Noise(7);
    let layers = samples.iter().enumerate().map(|(i, (_, values, color))| {
        let y = finite(values);
        let offset = |_: &f64| i as f64 + (noise.next() - 0.5) * jitter;
        let x: Vec<_> = y.iter().map(offset).collect();
        let side = i as f64;
        let mut layer = Layer::markers(x, y, marker, with_alpha(*color, 0.75));
        layer.padding = [0., 0., 0.04, 0.04];
        layer.marks.push(room(side));
        layer
    });
    categorical(layers.collect(), samples)
}

/// Keeps half a slot on both sides of a category without drawing anything.
fn room(position: f64) -> Mark<'static> {
    let lines = vec![[[position - 0.5, f64::NAN], [position + 0.5, f64::NAN]]];
    Mark::Segments {
        lines,
        pen: Pen::new([0; 4], 1.),
        colors: None,
        arrow: None,
    }
}

/// Every observation as a point. Near values sit side by side.
pub fn swarm(samples: &[Sample<'_>], marker: MarkerStyle) -> Built {
    let all = sorted(
        &samples
            .iter()
            .flat_map(|s| s.1)
            .copied()
            .collect::<Vec<_>>(),
    );
    if all.is_empty() {
        return Err(EMPTY.into());
    }
    let [low, high] = ends(&all);
    // Heights are relative because the plot size is not known here.
    let row = ((high - low) * f64::from(marker.diameter) / 460.).max(f64::MIN_POSITIVE);
    let mut layers = Vec::new();
    for (i, (_, values, color)) in samples.iter().enumerate() {
        let y = sorted(values);
        let mut offsets = Vec::with_capacity(y.len());
        let mut start = 0;
        while start < y.len() {
            let end = start + y[start..].partition_point(|v| *v <= y[start] + row);
            offsets.extend((0..end - start).map(|k| {
                let step = usize::div_ceil(k, 2);
                step as f64 * if k % 2 == 0 { 1. } else { -1. }
            }));
            start = end;
        }
        let widest = offsets.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let step = (0.4 / widest.max(1.)).min(0.035);
        let x: Vec<_> = offsets.iter().map(|v| i as f64 + v * step).collect();
        let mut layer = Layer::markers(x, y, marker, *color);
        layer.padding = [0., 0., 0.04, 0.04];
        layer.marks.push(room(i as f64));
        layers.push(layer);
    }
    categorical(layers, samples)
}

/// Overlapping density curves, one row per group, the first at the bottom.
pub fn ridgeline(samples: &[Sample<'_>], overlap: f64) -> Built {
    if !(overlap > 0. && overlap <= 10.) {
        return Err("Expected an overlap above 0 up to 10".into());
    }
    let mut curves = Vec::new();
    for (_, values, _) in samples {
        curves.push(density(values, None, 200)?);
    }
    let peak = curves
        .iter()
        .flat_map(|[_, y]| y)
        .copied()
        .fold(0., f64::max);
    let layers = curves.into_iter().zip(samples).enumerate();
    let layers = layers.map(|(i, ([x, y], (_, _, color)))| {
        let base = i as f64;
        let y: Vec<_> = y.iter().map(|v| base + v / peak * overlap).collect();
        let last = x.len() - 1;
        let mut ring: Vec<_> = x.iter().zip(&y).map(|(x, y)| [*x, *y]).collect();
        ring.push([x[last], base]);
        ring.push([x[0], base]);
        let polygon = Polygon::filled(ring, with_alpha(*color, 0.75));
        Layer::new(vec![
            Mark::Polygons(vec![polygon]),
            Mark::Line {
                x: x.into(),
                y: y.into(),
                pen: Pen::new([255, 255, 255, 255], 1.2),
            },
        ])
        // Lower rows are in front.
        .ordered(-(i as i32) - 1)
        .padded([0., 0., 0.03, 0.03])
    });
    let mut plot = categorical(layers.collect(), samples)?;
    plot.categories.swap(0, 1);
    Ok(plot)
}

/// Bin settings of [`histogram`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Bins {
    /// Number of bins. Chosen from the data when unset.
    pub count: Option<usize>,
    pub range: Option<[f64; 2]>,
    /// Scale to a total area of one.
    pub density: bool,
    pub cumulative: bool,
    /// Draw only the outline.
    pub outline: bool,
}

/// Histograms on shared bins.
pub fn histogram(samples: &[Sample<'_>], bins: Bins, scale: AxisScale) -> Built {
    let usable = |values: &[f64]| -> Vec<f64> {
        let values = values.iter().copied().filter(|v| scale.accepts(*v));
        sorted(&values.map(|v| scale.transform(v)).collect::<Vec<_>>())
    };
    let columns: Vec<_> = samples.iter().map(|s| usable(s.1)).collect();
    let all = sorted(&columns.concat());
    if all.is_empty() {
        return Err(EMPTY.into());
    }
    let [mut low, mut high] = bins
        .range
        .map_or_else(|| ends(&all), |range| range.map(|v| scale.transform(v)));
    if low == high {
        [low, high] = [low - 0.5, high + 0.5];
    }
    if !(low.is_finite() && high.is_finite() && low < high) {
        return Err("Expected an increasing histogram range".into());
    }
    let count = bins.count.unwrap_or_else(|| {
        // Freedman-Diaconis, or Sturges for data without a spread.
        let n = all.len() as f64;
        let width = 2. * (percentile(&all, 0.75) - percentile(&all, 0.25)) / n.cbrt();
        let count = if width > 0. {
            (high - low) / width
        } else {
            n.log2() + 1.
        };
        count.ceil().clamp(1., 200.) as usize
    });
    if !(1..=100_000).contains(&count) {
        return Err("Expected 1 to 100000 bins".into());
    }
    let edges: Vec<_> = linspace(low, high, count + 1)
        .map(|v| scale.invert(v))
        .collect();
    let mut layers = Vec::new();
    for (values, (name, _, color)) in columns.iter().zip(samples) {
        let mut counts = vec![0.0_f64; count];
        for v in values.iter().filter(|v| (low..=high).contains(*v)) {
            let bin = ((v - low) / (high - low) * count as f64) as usize;
            counts[bin.min(count - 1)] += 1.;
        }
        let total: f64 = counts.iter().sum();
        if bins.cumulative {
            let mut sum = 0.;
            for c in &mut counts {
                sum += *c;
                *c = sum;
            }
        }
        if bins.density && total > 0. {
            for (i, c) in counts.iter_mut().enumerate() {
                *c /= if bins.cumulative {
                    total
                } else {
                    total * (edges[i + 1] - edges[i])
                };
            }
        }
        let layer = if bins.outline {
            let mut x = vec![edges[0]];
            let mut y = vec![0.];
            for (edge, c) in edges.windows(2).zip(&counts) {
                x.extend(edge);
                y.extend([*c, *c]);
            }
            x.push(edges[count]);
            y.push(0.);
            Layer::line(x, y, Pen::new(*color, 1.8))
        } else {
            let alpha = if samples.len() > 1 { 0.5 } else { 0.85 };
            let bars = edges.windows(2).zip(&counts).filter(|(_, c)| **c > 0.);
            let gap = |edge: &[f64]| [edge[0], edge[1]];
            let bars = bars.map(|(edge, c)| {
                let bar = Polygon::rect(gap(edge), [0., *c], with_alpha(*color, alpha));
                // A thin line in the background color separates the bins.
                if count <= 80 {
                    bar.outlined(Pen::new([255, 255, 255, 220], 0.8))
                } else {
                    bar
                }
            });
            Layer::new(vec![Mark::Polygons(bars.collect())])
        };
        layers.push(layer.named(*name).padded([0., 0., 0., 0.04]));
    }
    let title = match (bins.density, bins.cumulative) {
        (true, false) => "Density",
        (true, true) => "Cumulative share",
        _ => "Count",
    };
    Ok(Plot {
        labels: [None, Some(title.into())],
        ..Plot::of(layers)
    })
}

/// Counts in a grid of `bins` cells. Rows follow Y.
fn grid_counts(
    x: &[f64],
    y: &[f64],
    bins: [usize; 2],
) -> Result<([Vec<f64>; 2], Vec<f64>), String> {
    same_length(&[x, y])?;
    if bins.iter().any(|b| !(2..=5000).contains(b)) {
        return Err("Expected 2 to 5000 bins per axis".into());
    }
    let pairs = x
        .iter()
        .zip(y)
        .filter(|(x, y)| x.is_finite() && y.is_finite());
    let pairs: Vec<_> = pairs.map(|(x, y)| [*x, *y]).collect();
    let range = |axis: usize| {
        let range = crate::layer::range(pairs.iter().map(|p| p[axis])).ok_or(EMPTY)?;
        Ok::<_, String>(if range[0] == range[1] {
            [range[0] - 0.5, range[1] + 0.5]
        } else {
            range
        })
    };
    let ranges = [range(0)?, range(1)?];
    let centers = [0, 1].map(|axis| {
        let [low, high] = ranges[axis];
        let step = (high - low) / bins[axis] as f64;
        (0..bins[axis])
            .map(|i| low + (i as f64 + 0.5) * step)
            .collect::<Vec<_>>()
    });
    let mut counts = vec![0.; bins[0] * bins[1]];
    for point in &pairs {
        let [column, row] = [0, 1].map(|axis| {
            let [low, high] = ranges[axis];
            let cell = (point[axis] - low) / (high - low) * bins[axis] as f64;
            (cell as usize).min(bins[axis] - 1)
        });
        counts[row * bins[0] + column] += 1.;
    }
    Ok((centers, counts))
}

/// Colored counts of points per cell. Suits millions of points.
pub fn histogram_2d(x: &[f64], y: &[f64], bins: [usize; 2], style: &FieldOptions) -> Built {
    let ([x, y], mut counts) = grid_counts(x, y, bins)?;
    for count in &mut counts {
        if *count == 0. {
            *count = f64::NAN;
        }
    }
    let field = FieldRequest {
        x: &x,
        y: &y,
        z: &counts,
    };
    let field = field.prepare().map_err(|e| e.to_string())?;
    Ok(Plot::of(vec![Layer::field(&field, style)?]))
}

/// Smooth density of points as filled contours.
pub fn density_2d(x: &[f64], y: &[f64], levels: usize, colors: &[[u8; 3]]) -> Built {
    const CELLS: usize = 90;
    const MARGIN: usize = 15;
    let (centers, counts) = grid_counts(x, y, [CELLS; 2])?;
    let size = CELLS + 2 * MARGIN;
    let steps = [0, 1].map(|a: usize| centers[a][1] - centers[a][0]);
    let axes = [0, 1].map(|a: usize| {
        let place = |i: usize| centers[a][0] + (i as f64 - MARGIN as f64) * steps[a];
        (0..size).map(place).collect::<Vec<_>>()
    });
    let mut grid = vec![0.; size * size];
    for row in 0..CELLS {
        for column in 0..CELLS {
            grid[(row + MARGIN) * size + column + MARGIN] = counts[row * CELLS + column];
        }
    }
    let total: f64 = counts.iter().sum();
    let factor = total.powf(-1. / 6.);
    for (axis, values) in [x, y].into_iter().enumerate() {
        let sd = deviation(&finite(values)) * factor / steps[axis];
        let sd = if sd.is_finite() {
            sd.clamp(0.8, 5.)
        } else {
            0.8
        };
        let reach = (3. * sd).ceil() as i64;
        let kernel: Vec<_> = (-reach..=reach)
            .map(|d| (-0.5 * (d as f64 / sd).powi(2)).exp())
            .collect();
        let norm: f64 = kernel.iter().sum();
        let stride = if axis == 0 { 1 } else { size };
        let mut smooth = vec![0.; grid.len()];
        for (index, value) in smooth.iter_mut().enumerate() {
            let along = (index / stride % size) as i64;
            for (d, weight) in (-reach..=reach).zip(&kernel) {
                if (0..size as i64).contains(&(along + d)) {
                    let other = index as i64 + d * stride as i64;
                    *value += grid[other as usize] * weight / norm;
                }
            }
        }
        grid = smooth;
    }
    let cell = steps[0] * steps[1] * total;
    grid.iter_mut().for_each(|v| *v /= cell);
    let field = FieldRequest {
        x: &axes[0],
        y: &axes[1],
        z: &grid,
    };
    let field = field.prepare().map_err(|e| e.to_string())?;
    let top = grid.iter().copied().fold(0., f64::max);
    if !(1..=256).contains(&levels) || top <= 0. {
        return Err("Expected 1 to 256 levels".into());
    }
    // The lowest band starts above zero, so empty regions stay clear.
    let count = levels as f64;
    let edges = (0..=levels).map(|i| top * (0.05 + 0.95 * i as f64 / count));
    let style = FieldOptions {
        style: FieldStyle::Levels(edges.collect()),
        colors: colors.to_vec(),
        limits: None,
    };
    Ok(Plot::of(vec![Layer::field(&field, &style)?]))
}

/// Points counted in hexagons, `columns` across the X range.
pub fn hexbin(x: &[f64], y: &[f64], columns: usize, colors: &[[u8; 3]]) -> Built {
    same_length(&[x, y])?;
    if !(2..=1000).contains(&columns) {
        return Err("Expected 2 to 1000 columns".into());
    }
    let pairs = x
        .iter()
        .zip(y)
        .filter(|(x, y)| x.is_finite() && y.is_finite());
    let pairs: Vec<_> = pairs.map(|(x, y)| [*x, *y]).collect();
    let range = |axis: usize| crate::layer::range(pairs.iter().map(|p| p[axis])).ok_or(EMPTY);
    let ([x0, x1], [y0, y1]) = (range(0)?, range(1)?);
    let wide = |low: f64, high: f64| if high > low { high - low } else { 1. };
    let size = wide(x0, x1) / columns as f64;
    // Regular hexagons on a plot that is 1.6 times as wide as it is high.
    let rows = (columns as f64 / 1.6 / 0.866).max(1.);
    let height = wide(y0, y1) / rows;
    let mut counts = std::collections::BTreeMap::<[i64; 2], usize>::new();
    for [px, py] in &pairs {
        let [u, v] = [(px - x0) / size, (py - y0) / height];
        let nearest = |row: f64| {
            let shift = if row.rem_euclid(2.) == 1. { 0.5 } else { 0. };
            let column = (u - shift).round();
            let distance = (u - column - shift).powi(2) + ((v - row) * 0.866).powi(2);
            (distance, [column as i64, row as i64])
        };
        let [a, b] = [nearest(v.floor()), nearest(v.floor() + 1.)];
        *counts
            .entry(if a.0 <= b.0 { a.1 } else { b.1 })
            .or_default() += 1;
    }
    let values: Vec<_> = counts.values().map(|c| *c as f64).collect();
    let most = values.iter().copied().fold(1., f64::max);
    let scale = ColorScale::over(&values, Some([0., most]), colors.to_vec())?;
    let cells = counts.iter().map(|([column, row], count)| {
        let shift = if row.rem_euclid(2) == 1 { 0.5 } else { 0. };
        let cx = x0 + (*column as f64 + shift) * size;
        let cy = y0 + *row as f64 * height;
        let corners = [
            [0., 2. / 3.],
            [0.5, 1. / 3.],
            [0.5, -1. / 3.],
            [0., -2. / 3.],
            [-0.5, -1. / 3.],
            [-0.5, 1. / 3.],
        ];
        let ring = corners.map(|[dx, dy]| [cx + dx * size, cy + dy * height]);
        Polygon::seamless(ring.to_vec(), scale.color(*count as f64))
    });
    let mut layer = Layer::new(vec![Mark::Polygons(cells.collect())]).ordered(-5);
    layer.color_scale = Some(scale);
    Ok(Plot::of(vec![layer]))
}

/// A matrix with named rows and columns and the values written in its cells.
/// The first row is at the top.
pub fn matrix(
    values: &[f64],
    rows: &[String],
    columns: &[String],
    digits: Option<usize>,
    style: &FieldOptions,
) -> Built {
    let [height, width] = [rows.len(), columns.len()];
    if height == 0 || width == 0 || values.len() != height * width {
        return Err("Expected one value per named row and column".into());
    }
    let limits = match style.limits {
        Some(limits) => Some(limits),
        None => crate::layer::range(values.iter().copied()),
    };
    let scale = ColorScale::over(values, limits, style.colors.clone())?;
    let mut polygons = Vec::new();
    let mut marks = Vec::new();
    for (index, &value) in values.iter().enumerate() {
        if !value.is_finite() {
            continue;
        }
        let (x, y) = ((index % width) as f64, (height - 1 - index / width) as f64);
        let color = scale.color(value);
        let cell = Polygon::rect([x - 0.5, x + 0.5], [y - 0.5, y + 0.5], color);
        polygons.push(cell.outlined(Pen::new([255, 255, 255, 160], 1.)));
        if let Some(digits) = digits {
            let text = format!("{value:.digits$}");
            marks.push(Mark::Text(
                Label::new(text, [x, y]).colored(super::readable(color)),
            ));
        }
    }
    marks.insert(0, Mark::Polygons(polygons));
    let edges = [-0.5, width as f64 - 0.5, -0.5, height as f64 - 0.5];
    let mut layer = Layer::new(marks).bounded(edges).ordered(-5);
    layer.color_scale = Some(scale);
    let names = |names: &[String]| names.to_vec();
    Ok(Plot {
        categories: [
            Some(names(columns)),
            Some(rows.iter().rev().cloned().collect()),
        ],
        ..Plot::of(vec![layer])
    })
}

/// Pearson correlation of every pair of columns, over their complete pairs.
pub fn correlations(columns: &[&[f64]]) -> Result<Vec<f64>, String> {
    same_length(columns)?;
    let pair = |a: &[f64], b: &[f64]| {
        let pairs = a
            .iter()
            .zip(b)
            .filter(|(a, b)| a.is_finite() && b.is_finite());
        let pairs: Vec<_> = pairs.collect();
        let n = pairs.len() as f64;
        let ma = pairs.iter().map(|p| p.0).sum::<f64>() / n;
        let mb = pairs.iter().map(|p| p.1).sum::<f64>() / n;
        let [mut ab, mut aa, mut bb] = [0.; 3];
        for (a, b) in pairs {
            let (da, db) = (a - ma, b - mb);
            ab += da * db;
            aa += da * da;
            bb += db * db;
        }
        (ab / (aa * bb).sqrt()).clamp(-1., 1.)
    };
    let rows = columns.iter();
    Ok(rows
        .flat_map(|a| columns.iter().map(|b| pair(a, b)))
        .collect())
}

/// Boxes, violins, means and fits that the core prepares.
pub fn from_core(plot: &PlotResult<'_>, colors: &[Rgba], style: &Style) -> Built {
    let mut layers = Vec::new();
    let categories = plot.categories();
    for (index, entry) in plot.request.entries.iter().enumerate() {
        let color = colors[index];
        let pen = Pen::new(color, style.width.max(1.2));
        let mut marks = Vec::new();
        let mut padding = [0., 0., 0.04, 0.04];
        match plot.geometry(index) {
            SeriesGeometry::Distribution {
                outline,
                segments,
                position,
                outliers,
            } => {
                let body = Polygon::filled(outline.clone(), with_alpha(color, 0.5));
                marks.push(Mark::Polygons(vec![body.outlined(pen.clone())]));
                marks.push(Mark::Segments {
                    lines: segments.clone(),
                    pen,
                    colors: None,
                    arrow: None,
                });
                marks.push(Mark::Markers {
                    x: vec![*position; outliers.len()].into(),
                    y: outliers.clone().into(),
                    style: MarkerStyle {
                        diameter: 6.,
                        ..style.marker
                    },
                    color,
                    colors: None,
                    sizes: None,
                });
                marks.push(room(*position));
            }
            SeriesGeometry::Mean {
                position,
                width,
                mean,
                deviation,
            } => {
                let sides = [position - width / 2., position + width / 2.];
                let bar = Polygon::rect(sides, [0., *mean], with_alpha(color, 0.8));
                marks.push(Mark::Polygons(vec![bar]));
                let mut ends = [*mean, *mean];
                if let Some(sd) = deviation {
                    ends = [mean - sd, mean + sd];
                    marks.push(Mark::Errors {
                        axis: 1,
                        bars: vec![[*position, ends[0], ends[1]]],
                        pen: Pen::new([24, 33, 47, 255], 1.2),
                        cap: 3.5,
                    });
                }
                marks.push(room(*position));
                padding = [
                    0.,
                    0.,
                    if ends[0] < 0. { 0.04 } else { 0. },
                    if ends[1] > 0. { 0.04 } else { 0. },
                ];
            }
            _ => continue,
        }
        let layer = Layer::new(marks).padded(padding);
        layers.push(if categories.is_some() {
            layer
        } else {
            layer.named(entry.name)
        });
    }
    if layers.is_empty() {
        return Err(EMPTY.into());
    }
    let names = categories.map(|names| names.into_iter().map(str::to_owned).collect());
    Ok(Plot {
        categories: [names, None],
        ..Plot::of(layers)
    })
}
