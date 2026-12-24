//! Lines, areas, bars and points.
use super::{same_length, Built, Plot, Style};
use crate::{
    layer::{with_alpha, ColorScale, Label, Layer, Mark, Pen, Polygon, Rgba},
    Theme,
};

pub fn line(x: Vec<f64>, y: Vec<f64>, style: &Style, markers: bool) -> Built {
    same_length(&[&x, &y])?;
    let mut layer = Layer::line(x.clone(), y.clone(), style.pen()).named(&style.name);
    if markers {
        let points = Layer::markers(x, y, style.marker, style.color);
        layer.marks.extend(points.marks);
        layer.padding = points.padding;
    }
    Ok(Plot::of(vec![layer]))
}

/// Values per point, the ramp that colors them and its limits.
pub type ColorValues<'a> = (&'a [f64], &'a [[u8; 3]], Option<[f64; 2]>);

/// Sizes and color values per point are optional.
pub fn scatter(
    x: Vec<f64>,
    y: Vec<f64>,
    sizes: Option<&[f64]>,
    values: Option<ColorValues<'_>>,
    style: &Style,
) -> Built {
    let count = same_length(&[&x, &y])?;
    let mut layer = Layer::markers(x, y, style.marker, style.color).named(&style.name);
    let Some(Mark::Markers {
        colors,
        sizes: diameters,
        ..
    }) = layer.marks.first_mut()
    else {
        unreachable!()
    };
    if let Some(sizes) = sizes {
        if sizes.len() != count {
            return Err("Expected one size per point".into());
        }
        *diameters = Some(sizes.iter().map(|v| *v as f32).collect());
    }
    if let Some((values, ramp, limits)) = values {
        if values.len() != count {
            return Err("Expected one color value per point".into());
        }
        let scale = ColorScale::over(values, limits, ramp.to_vec())?;
        let alpha = f64::from(style.color[3]) / 255.;
        let paint = |v: &f64| with_alpha(scale.color(*v), alpha);
        *colors = Some(values.iter().map(paint).collect());
        layer.color_scale = Some(scale);
    }
    Ok(Plot::of(vec![layer]))
}

/// Runs of samples with finite coordinates.
fn runs<'c>(columns: &'c [&[f64]]) -> impl Iterator<Item = std::ops::Range<usize>> + 'c {
    let count = columns.first().map_or(0, |c| c.len());
    let whole = move |i: &usize| columns.iter().all(|c| c[*i].is_finite());
    let mut next = 0;
    std::iter::from_fn(move || {
        let start = (next..count).find(whole)?;
        let end = (start..count).find(|i| !whole(i)).unwrap_or(count);
        next = end;
        Some(start..end)
    })
}

/// Filled region between two curves. An outline follows each of them on demand.
pub fn band(x: &[f64], low: &[f64], high: &[f64], style: &Style, edges: bool) -> Built {
    same_length(&[x, low, high])?;
    let columns = [x, low, high];
    let polygons = runs(&columns).filter(|r| r.len() > 1).map(|run| {
        let top = run.clone().map(|i| [x[i], high[i]]);
        let bottom = run.rev().map(|i| [x[i], low[i]]);
        Polygon::filled(top.chain(bottom).collect(), style.fill())
    });
    let mut marks = vec![Mark::Polygons(polygons.collect())];
    if edges {
        for edge in [low, high] {
            marks.push(Mark::Line {
                x: x.to_vec().into(),
                y: edge.to_vec().into(),
                pen: style.pen(),
            });
        }
    }
    let layer = Layer::new(marks).named(&style.name).ordered(-1);
    Ok(Plot::of(vec![layer]))
}

/// Region between a curve and `base` with a line along the curve.
pub fn area(x: Vec<f64>, y: Vec<f64>, base: f64, style: &Style) -> Built {
    let floor = vec![base; x.len()];
    let mut plot = band(&x, &floor, &y, style, false)?;
    let pen = style.pen();
    plot.layers[0].marks.push(Mark::Line {
        x: x.into(),
        y: y.into(),
        pen,
    });
    plot.layers[0].padding = [0., 0., 0., 0.04];
    Ok(plot)
}

/// How series share one position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stacking {
    #[default]
    Grouped,
    Stacked,
    /// Stacks scaled to a sum of 100.
    Percent,
    /// Stacks centered on zero. For areas only.
    Stream,
}

/// Named values, one per position.
pub type Group<'g> = (&'g str, &'g [f64], Rgba);

fn totals(groups: &[Group<'_>], count: usize) -> Vec<f64> {
    let sum = |i: usize| {
        let values = groups.iter().map(|g| g.1[i]).filter(|v| v.is_finite());
        values.map(f64::abs).sum::<f64>()
    };
    (0..count).map(sum).collect()
}

/// Areas on top of each other. The first group is at the bottom.
pub fn stacked_area(x: &[f64], groups: &[Group<'_>], mode: Stacking) -> Built {
    let columns: Vec<_> = std::iter::once(x)
        .chain(groups.iter().map(|g| g.1))
        .collect();
    let count = same_length(&columns)?;
    if groups.is_empty() {
        return Err("Expected at least one group".into());
    }
    let totals = totals(groups, count);
    let mut floor: Vec<_> = match mode {
        Stacking::Stream => totals.iter().map(|t| -t / 2.).collect(),
        _ => vec![0.; count],
    };
    let mut layers = Vec::new();
    for (name, values, color) in groups {
        let top: Vec<_> = (0..count)
            .map(|i| {
                let value = if values[i].is_finite() { values[i] } else { 0. };
                floor[i]
                    + match mode {
                        Stacking::Percent if totals[i] > 0. => value / totals[i] * 100.,
                        _ => value,
                    }
            })
            .collect();
        let style = Style {
            color: *color,
            fill_alpha: 0.85,
            ..Style::themed(&Theme::default(), 0)
        };
        let mut plot = band(x, &floor, &top, &style, false)?;
        for mark in &mut plot.layers[0].marks {
            if let Mark::Polygons(polygons) = mark {
                for polygon in polygons {
                    polygon.outline = Some(Pen::new([255, 255, 255, 200], 0.8));
                }
            }
        }
        layers.push(plot.layers.remove(0).named(*name));
        floor = top;
    }
    Ok(Plot::of(layers))
}

/// Where a step changes its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepAt {
    /// Hold each value until the next sample.
    #[default]
    After,
    /// Take the next value right after a sample.
    Before,
    Middle,
}

pub fn step(x: &[f64], y: &[f64], at: StepAt, style: &Style) -> Built {
    let count = same_length(&[x, y])?;
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for i in 0..count {
        if i > 0 {
            let corners = match at {
                StepAt::After => vec![[x[i], y[i - 1]]],
                StepAt::Before => vec![[x[i - 1], y[i]]],
                StepAt::Middle => {
                    let middle = x[i - 1] + (x[i] - x[i - 1]) / 2.;
                    vec![[middle, y[i - 1]], [middle, y[i]]]
                }
            };
            for [cx, cy] in corners {
                xs.push(cx);
                ys.push(cy);
            }
        }
        xs.push(x[i]);
        ys.push(y[i]);
    }
    let layer = Layer::line(xs, ys, style.pen()).named(&style.name);
    Ok(Plot::of(vec![layer.padded([0., 0., 0.03, 0.03])]))
}

pub fn stem(x: Vec<f64>, y: Vec<f64>, base: f64, style: &Style) -> Built {
    same_length(&[&x, &y])?;
    let stems = x
        .iter()
        .zip(&y)
        .filter(|(x, y)| x.is_finite() && y.is_finite());
    let lines = stems.map(|(&x, &y)| [[x, base], [x, y]]).collect();
    let mut layer = Layer::markers(x, y, style.marker, style.color).named(&style.name);
    let segments = Mark::Segments {
        lines,
        pen: style.pen(),
        colors: None,
        arrow: None,
    };
    layer.marks.insert(0, segments);
    Ok(Plot::of(vec![layer]))
}

/// Settings of [`bars`].
#[derive(Clone, Copy, Debug)]
pub struct BarOptions {
    pub stacking: Stacking,
    pub horizontal: bool,
    /// Share of the distance between positions that bars fill.
    pub width: f64,
    /// Write each value on its bar.
    pub values: bool,
    /// Place of the first group among this many side by side, for groups
    /// that come from several calls. The number of groups when unset.
    pub slot: Option<[usize; 2]>,
}

impl Default for BarOptions {
    fn default() -> Self {
        Self {
            stacking: Stacking::Grouped,
            horizontal: false,
            width: 0.8,
            values: false,
            slot: None,
        }
    }
}

/// Smallest distance between neighbors, or 1.
fn spacing(positions: &[f64]) -> f64 {
    let values = super::sorted(positions);
    let gaps = values.windows(2).map(|p| p[1] - p[0]).filter(|d| *d > 0.);
    let gap = gaps.fold(f64::INFINITY, f64::min);
    if gap.is_finite() {
        gap
    } else {
        1.
    }
}

/// Bars for several series. `errors` holds one optional column per series.
pub fn bars(
    positions: &[f64],
    groups: &[Group<'_>],
    errors: &[Option<&[f64]>],
    options: BarOptions,
) -> Built {
    let columns: Vec<_> = std::iter::once(positions)
        .chain(groups.iter().map(|g| g.1))
        .chain(errors.iter().copied().flatten())
        .collect();
    let count = same_length(&columns)?;
    if groups.is_empty() || !(options.width > 0. && options.width <= 1.) {
        return Err("Expected at least one series and a bar width above 0 up to 1".into());
    }
    let side_by_side = options.stacking == Stacking::Grouped;
    let share = options.width * spacing(positions);
    let [first, slots] = options.slot.unwrap_or([0, groups.len()]);
    let each = if side_by_side {
        share / slots.max(1) as f64
    } else {
        share
    };
    let totals = totals(groups, count);
    let turn = |across: f64, along: f64| {
        if options.horizontal {
            [along, across]
        } else {
            [across, along]
        }
    };
    let mut stacks = vec![[0.0_f64; 2]; count];
    let mut layers = Vec::new();
    let mut below = false;
    let mut above = false;
    for (index, (name, values, color)) in groups.iter().enumerate() {
        let mut polygons = Vec::new();
        let mut labels = Vec::new();
        let mut whiskers = Vec::new();
        for i in 0..count {
            let mut value = values[i];
            if !value.is_finite() || !positions[i].is_finite() {
                continue;
            }
            if options.stacking == Stacking::Percent && totals[i] > 0. {
                value *= 100. / totals[i];
            }
            let start = if side_by_side {
                positions[i] - share / 2. + (first + index) as f64 * each
            } else {
                positions[i] - share / 2.
            };
            let base = if side_by_side {
                0.
            } else {
                // Positive and negative parts grow away from zero.
                let stack = &mut stacks[i][usize::from(value < 0.)];
                let base = *stack;
                *stack += value;
                base
            };
            let end = base + value;
            below |= end < 0.;
            above |= end > 0.;
            let corners = [
                turn(start, base),
                turn(start + each, base),
                turn(start + each, end),
                turn(start, end),
            ];
            polygons.push(Polygon::filled(corners.to_vec(), *color));
            let center = start + each / 2.;
            let mut tip = end;
            if let Some(error) = errors.get(index).copied().flatten() {
                if error[i].is_finite() && error[i] >= 0. {
                    tip += if value < 0. { -error[i] } else { error[i] };
                    whiskers.push([center, end - error[i], end + error[i]]);
                }
            }
            if options.values {
                let text = carbonplot_core::axes::tick_labels(&[(value * 1e3).round() / 1e3]);
                let text = text.into_iter().next().unwrap_or_default();
                let mut label = if side_by_side {
                    let outward = if value < 0. { -5. } else { 5. };
                    let label = Label::new(text, turn(center, tip));
                    if options.horizontal {
                        let anchor = if value < 0. { 1. } else { 0. };
                        label.anchored([anchor, 0.5]).shifted([outward, 0.])
                    } else {
                        let anchor = if value < 0. { 0. } else { 1. };
                        label.anchored([0.5, anchor]).shifted([0., -outward * 0.4])
                    }
                } else {
                    Label::new(text, turn(center, base + value / 2.))
                        .colored(super::readable(*color))
                };
                label.size = Some(7.5);
                labels.push(Mark::Text(label));
            }
        }
        let mut marks = vec![Mark::Polygons(polygons)];
        if !whiskers.is_empty() {
            marks.push(Mark::Errors {
                axis: usize::from(!options.horizontal),
                bars: whiskers,
                pen: Pen::new([40, 48, 61, 255], 1.2),
                cap: 3.5,
            });
        }
        marks.extend(labels);
        layers.push(Layer::new(marks).named(*name));
    }
    // Bars keep standing on zero.
    let room = if options.values { 0.08 } else { 0.04 };
    let along = [if below { room } else { 0. }, if above { room } else { 0. }];
    let sides = 0.01;
    for layer in &mut layers {
        layer.padding = if options.horizontal {
            [along[0], along[1], sides, sides]
        } else {
            [sides, sides, along[0], along[1]]
        };
    }
    Ok(Plot::of(layers))
}

/// Running total with one bar per change and a final total bar.
pub fn waterfall(names: &[String], changes: &[f64], colors: [Rgba; 3], total: &str) -> Built {
    if names.len() != changes.len() || changes.is_empty() {
        return Err("Expected one name per change".into());
    }
    if !changes.iter().all(|v| v.is_finite()) {
        return Err("Expected finite changes".into());
    }
    let mut sum = 0.;
    let mut polygons = Vec::new();
    let mut links = Vec::new();
    let half = 0.36;
    for (i, change) in changes.iter().enumerate() {
        let x = i as f64;
        let color = colors[usize::from(*change < 0.)];
        polygons.push(Polygon::rect(
            [x - half, x + half],
            [sum, sum + change],
            color,
        ));
        sum += change;
        links.push([[x + half, sum], [x + 1. - half, sum]]);
    }
    let mut names = names.to_vec();
    if total.is_empty() {
        links.pop();
    } else {
        let x = changes.len() as f64;
        polygons.push(Polygon::rect([x - half, x + half], [0., sum], colors[2]));
        names.push(total.into());
    }
    let layer = Layer::new(vec![
        Mark::Polygons(polygons),
        Mark::Segments {
            lines: links,
            pen: Pen::new([110, 120, 135, 255], 1.).dashed(Some(vec![2., 2.])),
            colors: None,
            arrow: None,
        },
    ])
    .padded([0.02, 0.02, 0., 0.06]);
    Ok(Plot {
        categories: [Some(names), None],
        ..Plot::of(vec![layer])
    })
}

/// Error bars alone. Ends are distances from the sample.
pub fn errors(
    x: &[f64],
    y: &[f64],
    axis: usize,
    low: &[f64],
    high: &[f64],
    style: &Style,
) -> Built {
    let count = same_length(&[x, y, low, high])?;
    let bars = (0..count)
        .filter(|&i| low[i] >= 0. && high[i] >= 0. && x[i].is_finite() && y[i].is_finite())
        .map(|i| {
            let (across, value) = if axis == 0 {
                (y[i], x[i])
            } else {
                (x[i], y[i])
            };
            [across, value - low[i], value + high[i]]
        });
    let mark = Mark::Errors {
        axis,
        bars: bars.collect(),
        pen: Pen::new(style.color, style.width.max(1.2)),
        cap: 3.5,
    };
    let mut padding = [0.; 4];
    padding[2 * axis] = 0.04;
    padding[2 * axis + 1] = 0.04;
    let layer = Layer::new(vec![mark]).named(&style.name).padded(padding);
    Ok(Plot::of(vec![layer]))
}
