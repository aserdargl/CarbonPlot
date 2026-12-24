//! Shares, flows, schedules, prices and hierarchies.
use super::{arc, engineering::wedge, linspace, readable, same_length, Built, Noise, Plot, Style};
use crate::{
    layer::{with_alpha, Arrow, Label, Layer, Mark, Pen, Polygon, Rgba},
    MarkerStyle, Theme,
};
use std::f64::consts::{FRAC_PI_2, TAU};

const WHITE: Rgba = [255; 4];

/// Slices from the top clockwise. `hole` from 0 to below 1 makes a donut.
pub fn pie(names: &[String], values: &[f64], colors: &[Rgba], hole: f64, legend: bool) -> Built {
    if names.len() != values.len() || colors.len() != values.len() {
        return Err("Expected one name per value".into());
    }
    let total: f64 = values.iter().sum();
    if !(total.is_finite() && total > 0. && values.iter().all(|v| *v >= 0.)) {
        return Err("Expected values of zero or more with a positive sum".into());
    }
    if !(0. ..1.).contains(&hole) {
        return Err("Expected a hole from 0 to below 1".into());
    }
    let mut from = FRAC_PI_2;
    let mut layers = Vec::new();
    for ((name, value), &color) in names.iter().zip(values).zip(colors) {
        let share = value / total;
        let to = from - TAU * share;
        if share > 0. {
            let slice = Polygon::filled(wedge([0.; 2], [hole, 1.], [from, to]), color);
            let mut marks = vec![Mark::Polygons(vec![slice.outlined(Pen::new(WHITE, 1.4))])];
            let (sin, cos) = ((from + to) / 2.).sin_cos();
            let percent = format!("{:.1}%", share * 100.);
            if share >= 0.04 {
                let r = if hole > 0. { (1. + hole) / 2. } else { 0.66 };
                let label = Label::new(percent.clone(), [r * cos, r * sin]);
                marks.push(Mark::Text(label.colored(readable(color)).sized(8.5)));
            }
            if !legend {
                let text = if share >= 0.04 {
                    name.clone()
                } else {
                    format!("{name} {percent}")
                };
                let anchor = [if cos >= 0. { 0. } else { 1. }, 0.5];
                let label = Label::new(text, [1.06 * cos, 1.06 * sin]);
                marks.push(Mark::Text(label.anchored(anchor).sized(9.)));
            }
            let layer = Layer::new(marks).bounded([-1.25, 1.25, -1.08, 1.08]);
            layers.push(if legend { layer.named(name) } else { layer });
        }
        from = to;
    }
    Ok(Plot::bare(layers))
}

/// Values on spokes from a common center. `limit` is the value at the rim.
pub fn radar(axes: &[String], series: &[(&[f64], Style)], limit: Option<f64>) -> Built {
    let count = axes.len();
    if count < 3 || series.iter().any(|(v, _)| v.len() != count) {
        return Err("Expected at least three axes and one value per axis".into());
    }
    let all = series.iter().flat_map(|s| s.0);
    if !all.clone().all(|v| v.is_finite() && *v >= 0.) {
        return Err("Expected finite values of zero or more".into());
    }
    let most = limit.unwrap_or_else(|| all.copied().fold(0., f64::max));
    if !(most.is_finite() && most > 0.) {
        return Err("Expected a positive value".into());
    }
    let at = |i: usize, r: f64| {
        let (sin, cos) = (FRAC_PI_2 - TAU * i as f64 / count as f64).sin_cos();
        [r * cos, r * sin]
    };
    let ring = |r: f64| (0..count).map(|i| at(i, r)).collect::<Vec<_>>();
    let guide = [130, 140, 155, 140];
    let rings = (1..=4).map(|k| Polygon {
        rings: vec![ring(f64::from(k) / 4.)],
        fill: None,
        outline: Some(Pen::new(guide, 0.8)),
    });
    let mut marks = vec![
        Mark::Polygons(rings.collect()),
        Mark::Segments {
            lines: (0..count).map(|i| [[0.; 2], at(i, 1.)]).collect(),
            pen: Pen::new(guide, 0.8),
            colors: None,
            arrow: None,
        },
    ];
    for (i, name) in axes.iter().enumerate() {
        let [x, y] = at(i, 1.06);
        let across = if x.abs() < 0.05 {
            0.5
        } else if x > 0. {
            0.
        } else {
            1.
        };
        let label = Label::new(name, [x, y]).anchored([across, (0.5 + y / 2.) as f32]);
        marks.push(Mark::Text(label.sized(9.)));
    }
    let ticks = [0.25, 0.5, 0.75, 1.].map(|t| t * most);
    for (i, text) in carbonplot_core::axes::tick_labels(&ticks)
        .into_iter()
        .enumerate()
    {
        let label = Label::new(text, [0., (i + 1) as f64 / 4.]).sized(7.);
        marks.push(Mark::Text(label.anchored([0., 0.5]).shifted([4., 0.])));
    }
    let frame = Layer::new(marks)
        .ordered(-20)
        .bounded([-1.4, 1.4, -1.15, 1.2]);
    let mut layers = vec![frame];
    for (values, style) in series {
        let ring = values
            .iter()
            .enumerate()
            .map(|(i, v)| at(i, v / most))
            .collect();
        let shape = Polygon::filled(ring, style.fill()).outlined(style.pen());
        layers.push(Layer::new(vec![Mark::Polygons(vec![shape])]).named(&style.name));
    }
    Ok(Plot::bare(layers))
}

/// Rectangles with areas proportional to the values (squarified).
pub fn treemap(names: &[String], values: &[f64], colors: &[Rgba]) -> Built {
    if names.len() != values.len() || colors.len() != values.len() {
        return Err("Expected one name per value".into());
    }
    let total: f64 = values.iter().sum();
    if !(total.is_finite() && total > 0. && values.iter().all(|v| *v >= 0.)) {
        return Err("Expected values of zero or more with a positive sum".into());
    }
    let mut order: Vec<_> = (0..values.len()).filter(|i| values[*i] > 0.).collect();
    order.sort_by(|a, b| values[*b].total_cmp(&values[*a]));
    // The plot is wider than it is high.
    let [mut x, mut y, mut w, mut h] = [0., 0., 1.6, 1.];
    let area = |i: usize| values[i] / total * 1.6;
    let mut marks = vec![Mark::Polygons(Vec::new())];
    let mut start = 0;
    while start < order.len() {
        let side = f64::min(w, h);
        let worst = |row: &[usize]| {
            let sum: f64 = row.iter().map(|i| area(*i)).sum();
            let ratio = |i: &usize| {
                let (a, thick) = (area(*i), sum / side);
                let long = a / thick;
                (long / thick).max(thick / long)
            };
            row.iter().map(ratio).fold(0., f64::max)
        };
        let mut end = start + 1;
        while end < order.len() && worst(&order[start..=end]) <= worst(&order[start..end]) {
            end += 1;
        }
        let row = &order[start..end];
        let thick = row.iter().map(|i| area(*i)).sum::<f64>() / side;
        let mut along = 0.;
        for &i in row {
            let long = area(i) / thick;
            let [left, bottom, wide, high] = if w >= h {
                [x, y + h - along - long, thick, long]
            } else {
                [x + along, y + h - thick, long, thick]
            };
            along += long;
            let cell = Polygon::rect([left, left + wide], [bottom, bottom + high], colors[i]);
            if let Mark::Polygons(cells) = &mut marks[0] {
                cells.push(cell.outlined(Pen::new(WHITE, 2.)));
            }
            // Text is about 0.011 units wide per character at this size.
            let longest = names[i]
                .lines()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(0);
            let size = (wide / (longest.max(4) as f64) / 0.0125 * 8.).clamp(0., 12.);
            let size = size.min(high * 100.) as f32;
            if size >= 6. && high > 0.07 {
                let text = format!("{}\n{:.1}%", names[i], values[i] / total * 100.);
                let text = if high > 0.11 { text } else { names[i].clone() };
                let label = Label::new(text, [left + wide / 2., bottom + high / 2.]);
                marks.push(Mark::Text(label.colored(readable(colors[i])).sized(size)));
            }
        }
        if w >= h {
            x += thick;
            w -= thick;
        } else {
            h -= thick;
        }
        y += 0.;
        start = end;
    }
    let layer = Layer::new(marks).bounded([0., 1.6, 0., 1.]);
    Ok(Plot {
        axes: false,
        ..Plot::of(vec![layer])
    })
}

/// Flow of `value` from one node to another.
#[derive(Clone, Copy, Debug)]
pub struct Flow {
    pub from: usize,
    pub to: usize,
    pub value: f64,
}

/// Nodes in columns with bands as wide as the flows between them.
pub fn sankey(names: &[String], flows: &[Flow], colors: &[Rgba]) -> Built {
    let count = names.len();
    if flows.is_empty()
        || colors.len() != count
        || flows
            .iter()
            .any(|f| f.from >= count || f.to >= count || !(f.value.is_finite() && f.value > 0.))
    {
        return Err("Expected positive flows between named nodes".into());
    }
    let named = count;
    // Longest path from a source gives the column.
    let mut column = vec![0; count];
    for round in 0..=count {
        let mut changed = false;
        for f in flows {
            if column[f.to] < column[f.from] + 1 {
                column[f.to] = column[f.from] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
        if round == count {
            return Err("The flows contain a cycle".into());
        }
    }
    // Hidden nodes lead a long flow past the nodes in between.
    let mut hops = Vec::new();
    for flow in flows {
        let color = colors[flow.from];
        let mut from = flow.from;
        for between in column[flow.from] + 1..column[flow.to] {
            let to = column.len();
            column.push(between);
            hops.push((Flow { from, to, ..*flow }, color));
            from = to;
        }
        hops.push((Flow { from, ..*flow }, color));
    }
    let count = column.len();
    let (flows, shades): (Vec<_>, Vec<_>) = hops.into_iter().unzip();
    let used = |i: usize| flows.iter().any(|f| f.from == i || f.to == i);
    let through = |i: usize| {
        let sum = |out: bool| {
            let own = flows
                .iter()
                .filter(|f| if out { f.from == i } else { f.to == i });
            own.map(|f| f.value).sum::<f64>()
        };
        sum(true).max(sum(false))
    };
    let last = column.iter().copied().max().unwrap_or(0).max(1);
    let mut columns = vec![Vec::new(); last + 1];
    for i in (0..count).filter(|i| used(*i)) {
        columns[column[i]].push(i);
    }
    let gap = 0.04;
    let unit = columns
        .iter()
        .filter(|c| !c.is_empty())
        .map(|c| {
            let sum: f64 = c.iter().map(|i| through(*i)).sum();
            (1. - gap * (c.len() - 1) as f64).max(0.2) / sum
        })
        .fold(f64::INFINITY, f64::min);
    let mut top = vec![0.0_f64; count];
    let stack = |nodes: &[usize], top: &mut [f64]| {
        let sum: f64 = nodes.iter().map(|i| through(*i) * unit).sum();
        let mut y = 0.5 + (sum + gap * nodes.len().saturating_sub(1) as f64) / 2.;
        for &i in nodes {
            top[i] = y;
            y -= through(i) * unit + gap;
        }
    };
    for nodes in &columns {
        stack(nodes, &mut top);
    }
    // Sorting by the mean height of the neighbors removes most crossings.
    for round in 0..12 {
        for c in 0..=last {
            let c = if round % 2 == 0 { c } else { last - c };
            let mean = |i: usize, top: &[f64]| {
                let near = flows.iter().filter_map(|f| {
                    let other = if f.from == i {
                        f.to
                    } else if f.to == i {
                        f.from
                    } else {
                        return None;
                    };
                    Some((top[other] - through(other) * unit / 2., f.value))
                });
                let (sum, weight) =
                    near.fold((0., 0.), |(s, w), (y, value)| (s + y * value, w + value));
                sum / weight
            };
            let mut keyed: Vec<_> = columns[c].iter().map(|i| (mean(*i, &top), *i)).collect();
            keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
            columns[c] = keyed.into_iter().map(|k| k.1).collect();
            stack(&columns[c], &mut top);
        }
    }
    let wide = 0.028;
    let x = |i: usize| column[i] as f64 / last as f64 * (1. - wide);
    let mut order: Vec<_> = (0..flows.len()).collect();
    order.sort_by(|a, b| {
        let key = |i: usize| (top[flows[i].to], top[flows[i].from]);
        let (a, b) = (key(*a), key(*b));
        b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1))
    });
    let mut out = top.clone();
    let mut into = top.clone();
    let mut starts = vec![0.; flows.len()];
    for &i in &order {
        starts[i] = out[flows[i].from];
        out[flows[i].from] -= flows[i].value * unit;
    }
    order.sort_by(|a, b| top[flows[*b].from].total_cmp(&top[flows[*a].from]));
    let mut bands = Vec::new();
    for &i in &order {
        let f = flows[i];
        let end = into[f.to];
        into[f.to] -= f.value * unit;
        let [x0, x1] = [x(f.from) + wide, x(f.to)];
        let curve = |a: f64, b: f64| {
            linspace(0., 1., 40).map(move |t| {
                let s = t * t * (3. - 2. * t);
                [x0 + (x1 - x0) * t, a + (b - a) * s]
            })
        };
        let height = f.value * unit;
        let mut ring: Vec<_> = curve(starts[i], end).collect();
        let bottom: Vec<_> = curve(starts[i] - height, end - height).collect();
        ring.extend(bottom.into_iter().rev());
        bands.push(Polygon::filled(ring, with_alpha(shades[i], 0.42)));
    }
    let mut marks = vec![Mark::Polygons(bands)];
    let mut nodes = Vec::new();
    for i in (0..count).filter(|i| used(*i)) {
        let left = x(i);
        let height = through(i) * unit;
        let sides = [[left, left + wide], [top[i] - height, top[i]]];
        if i >= named {
            if let Some(flow) = flows.iter().position(|f| f.from == i) {
                let shade = with_alpha(shades[flow], 0.42);
                nodes.push(Polygon::rect(sides[0], sides[1], shade));
            }
            continue;
        }
        nodes.push(Polygon::rect(sides[0], sides[1], colors[i]));
        let on_left = column[i] == last;
        let at = [
            if on_left { left } else { left + wide },
            top[i] - height / 2.,
        ];
        let label = Label::new(&names[i], at).anchored([f32::from(u8::from(on_left)), 0.5]);
        let label = label.shifted([if on_left { -5. } else { 5. }, 0.]);
        marks.push(Mark::Text(label.sized(9.)));
    }
    marks.insert(1, Mark::Polygons(nodes));
    let layer = Layer::new(marks).bounded([-0.01, 1.01, -0.02, 1.02]);
    Ok(Plot {
        axes: false,
        ..Plot::of(vec![layer])
    })
}

/// Open, high, low and close per position.
pub fn candles(x: &[f64], [open, high, low, close]: [&[f64]; 4], colors: [Rgba; 2]) -> Built {
    let count = same_length(&[x, open, high, low, close])?;
    let sorted = super::sorted(x);
    let gaps = sorted.windows(2).map(|p| p[1] - p[0]).filter(|d| *d > 0.);
    let gap = gaps.fold(f64::INFINITY, f64::min);
    let half = if gap.is_finite() { gap * 0.34 } else { 0.34 };
    let mut bodies = Vec::new();
    let mut wicks = Vec::new();
    let mut shades = Vec::new();
    for i in 0..count {
        let prices = [open[i], high[i], low[i], close[i]];
        if !x[i].is_finite() || !prices.iter().all(|v| v.is_finite()) {
            continue;
        }
        if high[i] < open[i].max(close[i]) || low[i] > open[i].min(close[i]) {
            return Err("A high or low price lies inside its open and close range".into());
        }
        let color = colors[usize::from(close[i] < open[i])];
        let sides = [x[i] - half, x[i] + half];
        let body = Polygon::rect(sides, [open[i].min(close[i]), open[i].max(close[i])], color);
        // The outline keeps a body without a price change visible.
        bodies.push(body.outlined(Pen::new(color, 1.)));
        wicks.push([[x[i], low[i]], [x[i], high[i]]]);
        shades.push(color);
    }
    let layer = Layer::new(vec![
        Mark::Segments {
            lines: wicks,
            pen: Pen::new(colors[0], 1.2),
            colors: Some(shades),
            arrow: None,
        },
        Mark::Polygons(bodies),
    ]);
    Ok(Plot::of(vec![layer.padded([0.01, 0.01, 0.04, 0.04])]))
}

/// Horizontal bars from start to end. Equal task names share one row, and the
/// first row is on top. Links are pairs of bar numbers, earlier one first.
pub fn gantt(
    names: &[String],
    start: &[f64],
    end: &[f64],
    colors: &[Rgba],
    links: &[[usize; 2]],
) -> Built {
    let count = same_length(&[start, end])?;
    if names.len() != count || colors.len() != count {
        return Err("Expected one name, start and end per task".into());
    }
    if start
        .iter()
        .zip(end)
        .any(|(a, b)| !(a.is_finite() && b.is_finite() && a <= b))
    {
        return Err("Expected finite starts that are not after their ends".into());
    }
    let mut rows: Vec<String> = Vec::new();
    for name in names {
        if !rows.contains(name) {
            rows.push(name.clone());
        }
    }
    rows.reverse();
    let row = |i: usize| rows.iter().position(|r| *r == names[i]).unwrap_or(0) as f64;
    let bars = (0..count).map(|i| {
        let y = row(i);
        Polygon::rect([start[i], end[i]], [y - 0.32, y + 0.32], colors[i])
    });
    let mut marks = vec![Mark::Polygons(bars.collect())];
    let mut lines = Vec::new();
    let mut heads = Vec::new();
    for &[a, b] in links {
        if a >= count || b >= count {
            return Err("A link refers to a missing task".into());
        }
        let edge = row(b) + if row(b) < row(a) { 0.32 } else { -0.32 };
        lines.push([[end[a], row(a)], [start[b], row(a)]]);
        heads.push([[start[b], row(a)], [start[b], edge]]);
    }
    for (lines, arrow) in [(lines, None), (heads, Some(6.))] {
        marks.push(Mark::Segments {
            lines,
            pen: Pen::new([90, 100, 115, 255], 1.1),
            colors: None,
            arrow: arrow.map(Arrow::new),
        });
    }
    let range = crate::layer::range(start.iter().chain(end).copied()).unwrap_or([0., 1.]);
    let bounds = [range[0], range[1], -0.6, rows.len() as f64 - 0.4];
    Ok(Plot {
        categories: [None, Some(rows)],
        ..Plot::of(vec![Layer::new(marks)
            .bounded(bounds)
            .padded([0.01, 0.02, 0., 0.])])
    })
}

/// How the distance between clusters follows from their members.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Linkage {
    Single,
    Complete,
    Average,
    #[default]
    Ward,
}

/// Merge order of rows with `width` values: two clusters, distance and size.
/// Clusters from `rows` on are earlier merges.
pub fn cluster(
    values: &[f64],
    width: usize,
    linkage: Linkage,
) -> Result<Vec<([usize; 2], f64, usize)>, String> {
    if width == 0 || !values.len().is_multiple_of(width) || values.len() / width < 2 {
        return Err("Expected at least two rows of equal length".into());
    }
    if !values.iter().all(|v| v.is_finite()) {
        return Err("Expected finite values".into());
    }
    let rows: Vec<_> = values.chunks(width).collect();
    let n = rows.len();
    if n > 3000 {
        return Err("Expected at most 3000 rows".into());
    }
    let mut distance = vec![0.0_f64; n * n];
    for i in 0..n {
        for j in 0..i {
            let sum: f64 = rows[i]
                .iter()
                .zip(rows[j])
                .map(|(a, b)| (a - b).powi(2))
                .sum();
            distance[i * n + j] = sum.sqrt();
            distance[j * n + i] = sum.sqrt();
        }
    }
    let mut active: Vec<_> = (0..n).map(|i| (i, 1_usize)).collect();
    // Nearest-neighbor chain: O(n²) for these linkages.
    let mut alive = vec![true; n];
    let mut merges = Vec::new();
    let mut chain: Vec<usize> = Vec::new();
    while merges.len() < n - 1 {
        if chain.is_empty() {
            chain.push(alive.iter().position(|a| *a).unwrap_or(0));
        }
        let tip = chain[chain.len() - 1];
        let previous = chain.len().checked_sub(2).map(|i| chain[i]);
        let mut best = previous.unwrap_or(usize::MAX);
        let mut least = previous.map_or(f64::INFINITY, |p| distance[tip * n + p]);
        for j in (0..n).filter(|j| alive[*j] && *j != tip) {
            if distance[tip * n + j] < least {
                least = distance[tip * n + j];
                best = j;
            }
        }
        if Some(best) != previous {
            chain.push(best);
            continue;
        }
        chain.truncate(chain.len() - 2);
        let (a, b) = (tip.min(best), tip.max(best));
        let [na, nb] = [active[a].1 as f64, active[b].1 as f64];
        for k in (0..n).filter(|k| alive[*k] && *k != a && *k != b) {
            let [da, db] = [distance[a * n + k], distance[b * n + k]];
            let nk = active[k].1 as f64;
            let d = match linkage {
                Linkage::Single => da.min(db),
                Linkage::Complete => da.max(db),
                Linkage::Average => (na * da + nb * db) / (na + nb),
                Linkage::Ward => (((na + nk) * da * da + (nb + nk) * db * db - nk * least * least)
                    / (na + nb + nk))
                    .max(0.)
                    .sqrt(),
            };
            distance[a * n + k] = d;
            distance[k * n + a] = d;
        }
        alive[b] = false;
        active[a].1 += active[b].1;
        merges.push(([a, b], least, active[a].1));
    }
    // The chain finds merges out of order. Sorting and relabeling fixes that.
    merges.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut label: Vec<_> = (0..n).collect();
    fn root(label: &[usize], mut i: usize) -> usize {
        while label[i] != i {
            i = label[i];
        }
        i
    }
    let mut id: Vec<_> = (0..n).collect();
    let mut size = vec![1; n];
    let relabeled = merges.into_iter().enumerate().map(|(k, ([a, b], d, _))| {
        let [a, b] = [root(&label, a), root(&label, b)];
        let pair = [id[a].min(id[b]), id[a].max(id[b])];
        label[b] = a;
        size[a] += size[b];
        id[a] = n + k;
        (pair, d, size[a])
    });
    Ok(relabeled.collect())
}

/// Tree of merged clusters. Branches below `cut` take cluster colors.
pub fn dendrogram(
    merges: &[([usize; 2], f64, usize)],
    names: &[String],
    cut: Option<f64>,
    theme: &Theme,
) -> Built {
    let n = merges.len() + 1;
    if merges.is_empty() || names.len() != n {
        return Err("Expected one name per row".into());
    }
    let most = merges.iter().map(|m| m.1).fold(0., f64::max);
    let cut = cut.unwrap_or(most * 0.7);
    // Leaves from left to right without crossings.
    let mut order = Vec::with_capacity(n);
    let mut open = vec![2 * n - 2];
    while let Some(node) = open.pop() {
        if node < n {
            order.push(node);
        } else {
            let [a, b] = merges[node - n].0;
            open.extend([b, a]);
        }
    }
    let mut place = vec![[0.0_f64; 2]; 2 * n - 1];
    for (x, leaf) in order.iter().enumerate() {
        place[*leaf] = [x as f64, 0.];
    }
    // Clusters below the cut are numbered from left to right.
    let mut group = vec![None; 2 * n - 1];
    let mut next = 0;
    let mut open = vec![(2 * n - 2, None)];
    while let Some((node, inherited)) = open.pop() {
        let mut own = inherited;
        if own.is_none() && node >= n && merges[node - n].1 < cut {
            own = Some(next);
            next += 1;
        }
        group[node] = own;
        if node >= n {
            let [a, b] = merges[node - n].0;
            open.extend([(b, own), (a, own)]);
        }
    }
    let mut lines = Vec::new();
    let mut colors = Vec::new();
    for (k, ([a, b], height, _)) in merges.iter().enumerate() {
        let [[xa, ya], [xb, yb]] = [place[*a], place[*b]];
        place[n + k] = [(xa + xb) / 2., *height];
        let color = group[n + k].map_or([120, 130, 145, 255], |g| theme.color(g));
        for line in [
            [[xa, ya], [xa, *height]],
            [[xa, *height], [xb, *height]],
            [[xb, yb], [xb, *height]],
        ] {
            lines.push(line);
            colors.push(color);
        }
    }
    let layer = Layer::new(vec![Mark::Segments {
        lines,
        pen: Pen::new(theme.ink, 1.5),
        colors: Some(colors),
        arrow: None,
    }]);
    Ok(Plot {
        categories: [
            Some(order.iter().map(|i| names[*i].clone()).collect()),
            None,
        ],
        labels: [None, Some("Distance".into())],
        ..Plot::of(vec![layer
            .bounded([-0.6, n as f64 - 0.4, 0., most])
            .padded([0., 0., 0., 0.04])])
    })
}

/// Nodes and links placed by attraction and repulsion. `sizes` holds marker
/// diameters in logical pixels.
pub fn network(
    names: &[String],
    links: &[[usize; 2]],
    weights: Option<&[f64]>,
    sizes: Option<&[f64]>,
    colors: &[Rgba],
    directed: bool,
    marker: MarkerStyle,
) -> Built {
    let n = names.len();
    if n == 0 || n > 2000 || colors.len() != n || links.iter().flatten().any(|i| *i >= n) {
        return Err("Expected up to 2000 named nodes and links between them".into());
    }
    if weights.is_some_and(|w| w.len() != links.len()) || sizes.is_some_and(|s| s.len() != n) {
        return Err("Expected one weight per link and one size per node".into());
    }
    let mut noise = Noise(11);
    // A sunflower start is even and reproducible.
    let mut at: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let r = ((i as f64 + 0.5) / n as f64).sqrt();
            let t = i as f64 * 2.399_963 + noise.next() * 0.2;
            [r * t.cos(), r * t.sin()]
        })
        .collect();
    let ideal = (std::f64::consts::PI / n as f64).sqrt();
    let rounds = (60_000_000 / (n * n)).clamp(30, 400);
    for round in 0..rounds {
        let mut force = vec![[0.0_f64; 2]; n];
        for i in 0..n {
            for j in 0..i {
                let d = [at[i][0] - at[j][0], at[i][1] - at[j][1]];
                let squared = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
                for axis in 0..2 {
                    let push = ideal * ideal / squared * d[axis];
                    force[i][axis] += push;
                    force[j][axis] -= push;
                }
            }
            // A weak pull keeps separate parts on the page.
            for axis in 0..2 {
                force[i][axis] -= at[i][axis] * ideal * 0.6;
            }
        }
        for [a, b] in links {
            let d = [at[*a][0] - at[*b][0], at[*a][1] - at[*b][1]];
            let length = d[0].hypot(d[1]);
            for axis in 0..2 {
                let pull = length / ideal * d[axis];
                force[*a][axis] -= pull;
                force[*b][axis] += pull;
            }
        }
        let limit = 0.15 * (1. - round as f64 / rounds as f64) + 0.002;
        for (p, f) in at.iter_mut().zip(&force) {
            let length = f[0].hypot(f[1]).max(1e-12);
            for axis in 0..2 {
                p[axis] += f[axis] / length * length.min(limit);
            }
        }
    }
    let diameters: Vec<_> = (0..n)
        .map(|i| sizes.map_or(marker.diameter, |s| s[i] as f32))
        .collect();
    let strongest = weights.map_or(1., |w| w.iter().copied().fold(0., f64::max));
    let mut marks = Vec::new();
    // Links of similar weight share a stroke.
    for level in 1..=4 {
        let own = links.iter().enumerate().filter(|(i, _)| {
            let share = weights.map_or(0.25, |w| w[*i] / strongest);
            ((share * 4.).ceil() as i32).clamp(1, 4) == level
        });
        // Arrows end at the edge of their node, so each has its own gap.
        let own: Vec<_> = own.map(|(_, link)| *link).collect();
        let size = if directed { 1 } else { links.len().max(1) };
        for group in own.chunks(size) {
            marks.push(Mark::Segments {
                lines: group.iter().map(|[a, b]| [at[*a], at[*b]]).collect(),
                pen: Pen::new([120, 130, 145, 150], 0.4 + 0.8 * level as f32),
                colors: None,
                arrow: directed.then(|| Arrow {
                    length: 9.,
                    gap: diameters[group[0][1]] / 2. + 1.,
                }),
            });
        }
    }
    marks.push(Mark::Markers {
        x: at.iter().map(|p| p[0]).collect(),
        y: at.iter().map(|p| p[1]).collect(),
        style: marker,
        color: colors[0],
        colors: Some(colors.to_vec()),
        sizes: Some(diameters.clone()),
    });
    for ((name, p), diameter) in names.iter().zip(&at).zip(&diameters) {
        if !name.is_empty() {
            let label = Label::new(name, *p).anchored([0.5, 0.]);
            marks.push(Mark::Text(
                label.shifted([0., f64::from(*diameter) / 2. + 1.]),
            ));
        }
    }
    Ok(Plot::bare(vec![Layer::new(marks).padded([0.08; 4])]))
}

/// Rings of a hierarchy. `parents[i]` is the row that contains row `i`.
pub fn sunburst(
    names: &[String],
    parents: &[Option<usize>],
    values: &[f64],
    theme: &Theme,
) -> Built {
    let n = names.len();
    if n == 0 || parents.len() != n || values.len() != n {
        return Err("Expected one name, parent and value per row".into());
    }
    if parents.iter().flatten().any(|p| *p >= n)
        || !values.iter().all(|v| v.is_finite() && *v >= 0.)
    {
        return Err("Expected existing parents and values of zero or more".into());
    }
    let mut depth = vec![0; n];
    for (i, depth) in depth.iter_mut().enumerate() {
        let mut node = i;
        while let Some(parent) = parents[node] {
            *depth += 1;
            node = parent;
            if *depth > n {
                return Err("The parents contain a cycle".into());
            }
        }
    }
    // Parents hold at least the sum of their children.
    let mut order: Vec<_> = (0..n).collect();
    order.sort_by_key(|i| std::cmp::Reverse(depth[*i]));
    let mut size = values.to_vec();
    let mut children = vec![0.0_f64; n];
    for &i in &order {
        size[i] = size[i].max(children[i]);
        if let Some(parent) = parents[i] {
            children[parent] += size[i];
        }
    }
    let roots: Vec<_> = (0..n).filter(|i| parents[*i].is_none()).collect();
    let total: f64 = roots.iter().map(|i| size[*i]).sum();
    if total <= 0. {
        return Err("Expected a positive value".into());
    }
    let rings = depth.iter().max().unwrap_or(&0) + 1;
    let step = 0.8 / rings as f64;
    let mut marks = vec![Mark::Polygons(Vec::new())];
    let mut open: Vec<(usize, f64, Rgba)> = Vec::new();
    let mut angle = FRAC_PI_2;
    for (k, &root) in roots.iter().enumerate() {
        open.push((root, angle, theme.color(k)));
        angle -= size[root] / total * TAU;
    }
    while let Some((node, from, color)) = open.pop() {
        let share = size[node] / total;
        let to = from - share * TAU;
        let inner = 0.2 + depth[node] as f64 * step;
        if share > 0. {
            let shade = with_alpha(color, 1. - 0.7 * depth[node] as f64 / rings as f64);
            let ring = wedge([0.; 2], [inner, inner + step], [from, to]);
            if let Mark::Polygons(cells) = &mut marks[0] {
                cells.push(Polygon::filled(ring, shade).outlined(Pen::new(WHITE, 1.2)));
            }
            let middle = (from + to) / 2.;
            let r = inner + step / 2.;
            // The name reads along the radius and must fit between its sides.
            if share * TAU * r > 0.055 {
                let mut turn = middle.to_degrees().rem_euclid(360.);
                if (90. ..270.).contains(&turn) {
                    turn += 180.;
                }
                let fits = (step / 0.018) as usize;
                let name: String = if names[node].chars().count() > fits {
                    let short = names[node].chars().take(fits.saturating_sub(1));
                    short.chain(['…']).collect()
                } else {
                    names[node].clone()
                };
                let mut label = Label::new(name, [r * middle.cos(), r * middle.sin()]);
                label.rotation = turn as f32;
                let text = if depth[node] == 0 {
                    readable(color)
                } else {
                    [17, 24, 39, 255]
                };
                marks.push(Mark::Text(label.colored(text).sized(7.5)));
            }
        }
        let mut start = from;
        for child in (0..n).filter(|c| parents[*c] == Some(node)) {
            open.push((child, start, color));
            start -= size[child] / total * TAU;
        }
    }
    Ok(Plot::bare(vec![
        Layer::new(marks).bounded([-1.05, 1.05, -1.05, 1.05])
    ]))
}

/// A value on a half circle from `low` to `high`. `bands` color its parts.
pub fn gauge(
    value: f64,
    [low, high]: [f64; 2],
    bands: &[(f64, Rgba)],
    text: &str,
    ink: Rgba,
) -> Built {
    if !(value.is_finite() && low.is_finite() && high.is_finite() && low < high) {
        return Err("Expected a finite value and increasing limits".into());
    }
    let angle = |v: f64| std::f64::consts::PI * (1. - ((v - low) / (high - low)).clamp(0., 1.));
    let mut parts = Vec::new();
    let mut from = low;
    for &(to, color) in bands {
        parts.push(Polygon::filled(
            wedge([0.; 2], [0.72, 1.], [angle(from), angle(to)]),
            color,
        ));
        from = to;
    }
    let (sin, cos) = angle(value).sin_cos();
    let needle = vec![
        [0.9 * cos, 0.9 * sin],
        [0.035 * sin, -0.035 * cos],
        [-0.035 * sin, 0.035 * cos],
    ];
    parts.push(Polygon::filled(needle, ink));
    parts.push(Polygon::filled(arc([0.; 2], 0.06, 0., TAU).collect(), ink));
    let ends = carbonplot_core::axes::tick_labels(&[low, high]);
    let mut marks = vec![Mark::Polygons(parts)];
    for (text, x) in ends.into_iter().zip([-0.86, 0.86]) {
        marks.push(Mark::Text(Label::new(text, [x, -0.08]).sized(9.)));
    }
    marks.push(Mark::Text(Label::new(text, [0., -0.22]).sized(16.)));
    Ok(Plot::bare(vec![
        Layer::new(marks).bounded([-1.05, 1.05, -0.35, 1.05])
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters_match_known_merges_and_leaves_do_not_cross() {
        let values = [0., 1., 5., 7., 20.];
        let merges = cluster(&values, 1, Linkage::Single).unwrap();
        let pairs: Vec<_> = merges.iter().map(|m| (m.0, m.1, m.2)).collect();
        assert_eq!(
            pairs,
            [
                ([0, 1], 1., 2),
                ([2, 3], 2., 2),
                ([5, 6], 4., 4),
                ([4, 7], 13., 5)
            ]
        );
        let ward = cluster(&values, 1, Linkage::Ward).unwrap();
        // Ward distance of two pairs: sqrt(2·2·2/4)·|0.5 − 6|.
        assert!((ward[2].1 - 2.0_f64.sqrt() * 5.5).abs() < 1e-12);
        let names: Vec<_> = (0..5).map(|i| i.to_string()).collect();
        assert!(dendrogram(&merges, &names, None, &Theme::default()).is_ok());
        assert!(cluster(&[1.], 1, Linkage::Ward).is_err());
    }

    #[test]
    fn treemap_areas_follow_values() {
        let names: Vec<_> = "abcdef".chars().map(String::from).collect();
        let values = [6., 6., 4., 3., 2., 1.];
        let plot = treemap(&names, &values, &[[9; 4]; 6]).unwrap();
        let Mark::Polygons(cells) = &plot.layers[0].marks[0] else {
            panic!()
        };
        for (cell, value) in cells.iter().zip(values) {
            let r = &cell.rings[0];
            let area = (r[2][0] - r[0][0]) * (r[2][1] - r[0][1]);
            assert!((area - value / 22. * 1.6).abs() < 1e-12);
        }
    }

    #[test]
    fn cycles_and_bad_references_are_errors() {
        let names = ["a", "b"].map(String::from);
        let flow = |from, to| Flow {
            from,
            to,
            value: 1.,
        };
        assert!(sankey(&names, &[flow(0, 1), flow(1, 0)], &[[0; 4]; 2]).is_err());
        assert!(sankey(&names, &[flow(0, 2)], &[[0; 4]; 2]).is_err());
        assert!(sankey(&names, &[flow(0, 1)], &[[0; 4]; 2]).is_ok());
        let theme = Theme::default();
        assert!(sunburst(&names, &[Some(1), Some(0)], &[1., 1.], &theme).is_err());
    }
}
