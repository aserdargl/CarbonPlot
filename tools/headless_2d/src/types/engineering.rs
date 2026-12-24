//! Frequency response, impedance and wind.
use super::{arc, basic, same_length, science::polar_axes, Built, Curve, Plot, Style};
use crate::layer::{Arrow, Label, Layer, Mark, Pen, Polygon, Rgba};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Real and imaginary part.
type Complex = [f64; 2];

fn divide([a, b]: Complex, [c, d]: Complex) -> Complex {
    let n = c * c + d * d;
    [(a * c + b * d) / n, (b * c - a * d) / n]
}

/// Value of a polynomial with the highest power first at `s = jω`.
fn polynomial(coefficients: &[f64], omega: f64) -> Complex {
    coefficients
        .iter()
        .fold([0.; 2], |[re, im], c| [c - im * omega, re * omega])
}

/// Response of `numerator / denominator` over angular frequencies. Both hold
/// the coefficients of s with the highest power first.
pub fn response(
    numerator: &[f64],
    denominator: &[f64],
    omega: &[f64],
) -> Result<[Vec<f64>; 2], String> {
    let valid = |c: &[f64]| c.iter().all(|v| v.is_finite()) && c.iter().any(|v| *v != 0.);
    if !valid(numerator) || !valid(denominator) {
        return Err("Expected finite coefficients that are not all zero".into());
    }
    if !omega.iter().all(|w| w.is_finite() && *w > 0.) {
        return Err("Expected positive frequencies".into());
    }
    let value = |w: &f64| divide(polynomial(numerator, *w), polynomial(denominator, *w));
    let (re, im) = omega.iter().map(|w| value(w).into()).unzip();
    Ok([re, im])
}

/// Logarithmic frequencies that cover the corner frequencies of a system.
pub fn corner_frequencies(numerator: &[f64], denominator: &[f64]) -> Vec<f64> {
    let mut corners = Vec::new();
    for c in [numerator, denominator] {
        let used: Vec<_> = c
            .iter()
            .rev()
            .enumerate()
            .filter(|(_, v)| **v != 0.)
            .collect();
        for pair in used.windows(2) {
            let ((low, a), (high, b)) = (pair[0], pair[1]);
            corners.push((a / b).abs().powf(1. / (high - low) as f64));
        }
    }
    let [low, high] = crate::layer::range(corners).unwrap_or([1., 1.]);
    let [from, to] = [low.log10().floor() - 1., high.log10().ceil() + 1.];
    super::linspace(from, to, 600)
        .map(|v| 10_f64.powf(v))
        .collect()
}

/// Magnitude in decibels and unwrapped phase in degrees.
pub fn bode(omega: &[f64], re: &[f64], im: &[f64], style: &Style) -> Result<[Plot; 2], String> {
    let count = same_length(&[omega, re, im])?;
    let gain: Vec<_> = (0..count)
        .map(|i| 20. * re[i].hypot(im[i]).log10())
        .collect();
    let mut phase: Vec<f64> = Vec::with_capacity(count);
    for i in 0..count {
        let angle = im[i].atan2(re[i]).to_degrees();
        let turns = phase
            .last()
            .map_or(0., |last| ((last - angle) / 360.).round());
        phase.push(angle + 360. * turns);
    }
    let mut plots = [gain, phase].map(|y| basic::line(omega.to_vec(), y, style, false));
    for (plot, label) in plots.iter_mut().zip(["Magnitude (dB)", "Phase (°)"]) {
        if let Ok(plot) = plot {
            plot.labels = [Some("Frequency (rad/s)".into()), Some(label.into())];
            plot.layers[0].padding = [0., 0., 0.05, 0.05];
        }
    }
    let [gain, phase] = plots;
    Ok([gain?, phase?])
}

/// Response in the complex plane with its mirror image and the point −1.
pub fn nyquist(re: &[f64], im: &[f64], style: &Style) -> Built {
    let count = same_length(&[re, im])?;
    let mirrored = im.iter().map(|v| -v).collect::<Vec<_>>();
    let mirror = style.pen().dashed(super::dash_pattern("dashed").flatten());
    let mut layers = vec![
        Layer::line(re.to_vec(), mirrored, mirror).padded([0.05; 4]),
        Layer::line(re.to_vec(), im.to_vec(), style.pen())
            .named(&style.name)
            .padded([0.05; 4]),
    ];
    // Arrow in the direction of rising frequency, halfway along the curve.
    let length = |i: usize| (re[i] - re[i - 1]).hypot(im[i] - im[i - 1]);
    let total: f64 = (1..count).map(length).filter(|v| v.is_finite()).sum();
    let mut sum = 0.;
    for i in 1..count {
        sum += length(i);
        if sum >= total / 2. {
            layers.push(Layer::new(vec![Mark::Segments {
                lines: vec![[[re[i - 1], im[i - 1]], [re[i], im[i]]]],
                pen: style.pen(),
                colors: None,
                arrow: Some(Arrow::new(10.)),
            }]));
            break;
        }
    }
    let red = [200, 40, 40, 255];
    let marker = crate::MarkerStyle {
        shape: crate::MarkerShape::Cross,
        diameter: 10.,
        ..Default::default()
    };
    layers.push(Layer::markers(vec![-1.], vec![0.], marker, red));
    Ok(Plot {
        equal_aspect: true,
        labels: [Some("Real part".into()), Some("Imaginary part".into())],
        ..Plot::of(layers)
    })
}

/// Reflection coefficients of impedances on a Smith chart. Impedances are
/// divided by `reference`.
pub fn smith(curves: &[Curve<'_, 2>], reference: f64) -> Built {
    if !(reference.is_finite() && reference > 0.) {
        return Err("Expected a positive reference impedance".into());
    }
    let guide: Rgba = [120, 132, 150, 140];
    let mut rings = Vec::new();
    let mut arcs = Vec::new();
    let mut labels = Vec::new();
    let text = |v: f64| format!("{v}");
    for r in [0.2, 0.5, 1., 2., 5.] {
        let radius = 1. / (1. + r);
        rings.push(Polygon {
            rings: vec![arc([r / (1. + r), 0.], radius, 0., TAU).collect()],
            fill: None,
            outline: Some(Pen::new(guide, 0.8)),
        });
        let at = [(r - 1.) / (r + 1.), 0.];
        labels.push(Mark::Text(
            Label::new(text(r), at).sized(7.).shifted([8., -7.]),
        ));
    }
    for x in [0.2, 0.5, 1., 2., 5.] {
        for sign in [1., -1.] {
            // From an open circuit at (1, 0) to the rim where r is zero.
            let points = (0..=80).map(|i| {
                let r = (f64::from(i) / 80. * 6.).exp_m1();
                let [re, im] = divide([r - 1., sign * x], [r + 1., sign * x]);
                [re, im]
            });
            let points: Vec<_> = points.chain([[1., 0.]]).collect();
            arcs.extend(points.windows(2).map(|p| [p[0], p[1]]));
            let [re, im] = divide([-1., sign * x], [1., sign * x]);
            let name = format!("{}{x}j", if sign < 0. { "−" } else { "" });
            labels.push(Mark::Text(
                Label::new(name, [re * 1.09, im * 1.09]).sized(7.5),
            ));
        }
    }
    rings.push(Polygon {
        rings: vec![arc([0.; 2], 1., 0., TAU).collect()],
        fill: None,
        outline: Some(Pen::new([70, 80, 95, 255], 1.3)),
    });
    let mut marks = vec![Mark::Polygons(rings)];
    marks.push(Mark::Segments {
        lines: arcs.into_iter().chain([[[-1., 0.], [1., 0.]]]).collect(),
        pen: Pen::new(guide, 0.8),
        colors: None,
        arrow: None,
    });
    marks.extend(labels);
    let axes = Layer::new(marks).ordered(-20);
    let mut layers = vec![axes.bounded([-1.2, 1.2, -1.16, 1.16])];
    for curve in curves {
        let [re, im] = curve.data;
        same_length(&curve.data)?;
        let gamma = re.iter().zip(im).map(|(re, im)| {
            let [r, x] = [re / reference, im / reference];
            let [a, b] = divide([r - 1., x], [r + 1., x]);
            (a, b)
        });
        let (x, y): (Vec<_>, Vec<_>) = gamma.unzip();
        layers.push(curve.layer(x, y));
    }
    Ok(Plot::bare(layers))
}

/// Share of wind from each direction, stacked by speed class. Directions are
/// degrees clockwise from north. `limits` separates the speed classes.
pub fn wind_rose(
    direction: &[f64],
    speed: &[f64],
    sectors: usize,
    limits: &[f64],
    colors: &[Rgba],
) -> Built {
    same_length(&[direction, speed])?;
    if !(4..=72).contains(&sectors) {
        return Err("Expected 4 to 72 sectors".into());
    }
    if !limits.windows(2).all(|p| p[0] < p[1]) || colors.len() != limits.len() + 1 {
        return Err("Expected increasing speed limits".into());
    }
    let classes = limits.len() + 1;
    let mut counts = vec![0.0_f64; sectors * classes];
    let mut total = 0.;
    for (d, s) in direction.iter().zip(speed) {
        if d.is_finite() && s.is_finite() {
            let sector = (d.rem_euclid(360.) / 360. * sectors as f64).round() as usize % sectors;
            let class = limits.partition_point(|limit| limit <= s);
            counts[sector * classes + class] += 1.;
            total += 1.;
        }
    }
    if total == 0. {
        return Err("Expected at least one finite observation".into());
    }
    counts.iter_mut().for_each(|c| *c *= 100. / total);
    let most = counts
        .chunks(classes)
        .map(|c| c.iter().sum::<f64>())
        .fold(0., f64::max);
    let (axes, _) = polar_axes(most, true);
    let mut layers = vec![axes];
    let mut inner = vec![0.0_f64; sectors];
    let half = PI / sectors as f64 * 0.86;
    for (class, &color) in colors.iter().enumerate() {
        let mut wedges = Vec::new();
        for sector in 0..sectors {
            let share = counts[sector * classes + class];
            if share > 0. {
                let middle = FRAC_PI_2 - TAU * sector as f64 / sectors as f64;
                let [from, to] = [inner[sector], inner[sector] + share];
                wedges.push(
                    Polygon::filled(
                        wedge([0.; 2], [from, to], [middle - half, middle + half]),
                        color,
                    )
                    .outlined(Pen::new([255, 255, 255, 220], 0.6)),
                );
                inner[sector] = to;
            }
        }
        if wedges.is_empty() {
            continue;
        }
        let name = match class {
            0 if limits.is_empty() => String::new(),
            0 => format!("< {}", limits[0]),
            c if c == limits.len() => format!("≥ {}", limits[c - 1]),
            c => format!("{}–{}", limits[c - 1], limits[c]),
        };
        layers.push(Layer::new(vec![Mark::Polygons(wedges)]).named(name));
    }
    Ok(Plot::bare(layers))
}

/// Ring segment between two radii and two angles.
pub(crate) fn wedge(center: [f64; 2], [r0, r1]: [f64; 2], [a, b]: [f64; 2]) -> Vec<[f64; 2]> {
    let mut ring: Vec<_> = arc(center, r1, a, b).collect();
    if r0 > 0. {
        ring.extend(arc(center, r0, b, a));
    } else {
        ring.push(center);
    }
    ring
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_pass_response_and_unwrapped_phase() {
        let omega = corner_frequencies(&[1.], &[1., 3., 3., 1.]);
        assert!(omega[0] <= 0.1 && omega[599] >= 10.);
        let [re, im] = response(&[1.], &[1., 3., 3., 1.], &omega).unwrap();
        // Three poles at 1 rad/s lose 9 dB and 135° there.
        let [r1, i1] = response(&[1.], &[1., 3., 3., 1.], &[1.]).unwrap();
        assert!((r1[0].hypot(i1[0]) - 8.0_f64.powf(-0.5)).abs() < 1e-12);
        let style = Style::themed(&crate::Theme::default(), 0);
        let [_, phase] = bode(&omega, &re, &im, &style).unwrap();
        let Mark::Line { y, .. } = &phase.layers[0].marks[0] else {
            panic!()
        };
        assert!(y[599] < -200. && y.windows(2).all(|p| p[1] <= p[0]));
        assert!(response(&[0.], &[1.], &[1.]).is_err());
    }
}
