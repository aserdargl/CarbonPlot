//! What lies under a position, for tooltips and selection.
use crate::{axis::civil, layer::Mark, Chart};
use serde::Serialize;

/// The sample, cell or shape under a position.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pick {
    /// Legend text of the layer, or an empty text.
    pub name: String,
    /// Number of the layer in [`Chart::layers`] and of the item in its mark.
    pub layer: usize,
    pub index: usize,
    /// Logical pixel that a tooltip can point to.
    pub at: [f64; 2],
    /// Values as text in the form of their axes.
    pub x: String,
    pub y: String,
    /// Value of a heatmap cell.
    pub value: Option<String>,
}

/// `value` with up to six significant digits.
fn number(value: f64) -> String {
    let size = value.abs();
    if value == 0. || !value.is_finite() {
        return format!("{value}");
    }
    if !(1e-4..1e7).contains(&size) {
        let text = format!("{value:.5e}");
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        return format!("{mantissa}e{exponent}");
    }
    let digits = (5 - size.log10().floor() as i32).max(0) as usize;
    let text = format!("{value:.digits$}");
    if text.contains('.') {
        let text = text.trim_end_matches('0').trim_end_matches('.');
        text.to_owned()
    } else {
        text
    }
}

fn moment(seconds: f64) -> String {
    let day = (seconds / 86_400.).floor();
    let (year, month, date) = civil(day as i64);
    let rest = (seconds - day * 86_400.) as u32;
    let text = format!("{year:04}-{month:02}-{date:02}");
    if rest == 0 {
        return text;
    }
    let [h, m, s] = [rest / 3600, rest / 60 % 60, rest % 60];
    format!("{text} {h:02}:{m:02}:{s:02}")
}

fn inside(ring: &[[f64; 2]], [x, y]: [f64; 2]) -> bool {
    let mut odd = false;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + ring.len() - 1) % ring.len()];
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

impl Chart<'_> {
    /// Text of a value on the X (0) or Y (1) axis.
    fn describe(&self, axis: usize, value: f64) -> String {
        let settings = &self.axis_options()[axis];
        if let Some(names) = &settings.categories {
            let slot = value.round();
            if slot >= 0. && (slot as usize) < names.len() {
                return names[slot as usize].clone();
            }
        }
        if settings.time {
            return moment(value);
        }
        format!("{}{}{}", settings.prefix, number(value), settings.suffix)
    }

    /// The topmost item within `reach` logical pixels of a position. Points
    /// win over the areas that hold them.
    pub fn pick(&self, view: Option<[f64; 4]>, at: [f64; 2], reach: f64) -> Option<Pick> {
        let mut nearest = reach * reach;
        let mut found = None;
        let mut behind = None;
        for (number_of, layer) in self.layers().iter().enumerate() {
            let (space, plot) = self.layer_pixels(view, layer)?;
            let [px, py] = at.map(|v| v as f32);
            let room = reach as f32;
            if px < plot.left() - room
                || px > plot.right() + room
                || py < plot.top() - room
                || py > plot.bottom() + room
            {
                return None;
            }
            let name = layer.name.clone().unwrap_or_default();
            let pick = |index, at, [x, y]: [f64; 2]| Pick {
                name: name.clone(),
                layer: number_of,
                index,
                at,
                x: self.describe(0, x),
                y: self.describe(1, y),
                value: None,
            };
            for mark in &layer.marks {
                match mark {
                    Mark::Line { x, y, .. } | Mark::Markers { x, y, .. } => {
                        for (index, (&x, &y)) in x.iter().zip(y.iter()).enumerate() {
                            let [cx, cy] = space.place(x, y);
                            let distance = (cx - at[0]).powi(2) + (cy - at[1]).powi(2);
                            // A gap gives NaN, which is never nearer.
                            if distance <= nearest {
                                nearest = distance;
                                found = Some(pick(index, [cx, cy], [x, y]));
                            }
                        }
                    }
                    Mark::Polygons(polygons) => {
                        for (index, polygon) in polygons.iter().enumerate() {
                            let Some(outline) = polygon.rings.first() else {
                                continue;
                            };
                            if polygon.fill.is_none() || outline.len() < 3 {
                                continue;
                            }
                            let ring: Vec<_> =
                                outline.iter().map(|p| space.place(p[0], p[1])).collect();
                            if !inside(&ring, at) {
                                continue;
                            }
                            let range = |axis: usize| {
                                let values = outline.iter().map(|p| p[axis]);
                                crate::layer::range(values).unwrap_or_default()
                            };
                            let [xs, ys] = [range(0), range(1)];
                            let center = [xs, ys].map(|[a, b]| a + (b - a) / 2.);
                            let mut own = pick(index, at, center);
                            if outline.len() == 4 {
                                // The side along the values tells the size of a bar.
                                let along = usize::from(!self.names_on_y());
                                let [low, high] = [xs, ys][along];
                                let size = if high <= 0. { low - high } else { high - low };
                                let text = self.describe(along, size);
                                if along == 0 {
                                    own.x = text;
                                } else {
                                    own.y = text;
                                }
                            } else if !self.has_axes() {
                                (own.x, own.y) = Default::default();
                            }
                            behind = Some(own);
                        }
                    }
                    Mark::Field(field) => {
                        let Some(data) = self.data_at(view, at) else {
                            continue;
                        };
                        if let Some((index, value)) = field.value_at(data) {
                            behind = Some(Pick {
                                value: Some(number(value)),
                                ..pick(index, at, data)
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        found.or(behind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{spec::ChartSpec, SANS};

    fn chart(json: &str) -> Chart<'static> {
        ChartSpec::parse(json).unwrap().chart(SANS).unwrap()
    }

    #[test]
    fn numbers_and_times_are_short() {
        for (value, text) in [
            (0., "0"),
            (1200., "1200"),
            (0.1 + 0.2, "0.3"),
            (-1.234_567_8e9, "-1.23457e9"),
            (1e-7, "1e-7"),
        ] {
            assert_eq!(number(value), text);
        }
        assert_eq!(moment(86_400.), "1970-01-02");
        assert_eq!(moment(86_461.), "1970-01-02 00:01:01");
    }

    #[test]
    fn picks_points_bars_and_cells() {
        let line = chart(r#"{"layers":[{"kind":"line","x":[0,1,2],"y":[5,7,null],"name":"a"}]}"#);
        let at = line.pixel_of(None, [1., 7.]).unwrap();
        let pick = line.pick(None, [at[0] + 3., at[1]], 10.).unwrap();
        assert_eq!((pick.name.as_str(), pick.index), ("a", 1));
        assert_eq!((pick.x.as_str(), pick.y.as_str()), ("1", "7"));
        assert_eq!(line.pick(None, [at[0] - 200., at[1]], 10.), None);

        let bars = chart(
            r#"{"layers":[{"kind":"bar","mode":"stack","categories":["p","q"],"names":["a","b"],"values":[[1,2],[3,4]]}]}"#,
        );
        let at = bars.pixel_of(None, [1., 4.]).unwrap();
        let pick = bars.pick(None, at, 5.).unwrap();
        assert_eq!(
            (pick.name, pick.x, pick.y),
            ("b".into(), "q".into(), "4".into())
        );

        let cells = chart(r#"{"layers":[{"kind":"heatmap","z":[1,2,3,4],"shape":[2,2]}]}"#);
        let at = cells.pixel_of(None, [1., 1.]).unwrap();
        assert_eq!(cells.pick(None, at, 5.).unwrap().value.unwrap(), "4");
    }
}
