use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write;

/// Select the first painted legend row that contains the pointer.
pub fn pick_row(rows: &[[f64; 4]], position: [f64; 2]) -> Option<usize> {
    rows.iter()
        .position(|&rect| crate::picking::contains_screen_point(rect, position))
}

pub fn resize_handle_distance([x, y, width, height]: [f64; 4], position: [f64; 2]) -> f64 {
    (position[0] - (x + width)).abs() + (position[1] - (y + height)).abs()
}

pub(crate) fn bound_size(
    requested: [f64; 2],
    viewport: [f64; 2],
    minimum: [f64; 2],
) -> Result<(f64, f64), String> {
    if requested
        .iter()
        .chain(&viewport)
        .chain(&minimum)
        .any(|v| !v.is_finite() || *v <= 0.)
    {
        return Err("Invalid legend size".into());
    }
    let bound = |i: usize| {
        requested[i]
            .max(minimum[i].min(viewport[i]))
            .min(viewport[i])
    };
    Ok((bound(0), bound(1)))
}

/// Resize from the gesture's initial rectangle and retain its plot-relative origin.
pub fn resize_geometry(
    origin: [f64; 2],
    position: [f64; 2],
    [x, y, width, height]: [f64; 4],
    [plot_x, plot_y, plot_width, plot_height]: [f64; 4],
    minimum: [f64; 2],
    start_distance: f64,
) -> Result<Option<[f64; 4]>, String> {
    let dx = position[0] - origin[0];
    let dy = position[1] - origin[1];
    if dx.abs() + dy.abs() < start_distance {
        return Ok(None);
    }
    let (width, height) = bound_size(
        [(width + dx).max(1.), (height + dy).max(1.)],
        [plot_width, plot_height],
        minimum,
    )?;
    Ok(Some([x - plot_x, y - plot_y, width, height]))
}

#[cfg(test)]
#[test]
fn resize_starts_at_threshold_and_keeps_the_initial_origin() {
    let rect = [39.5, 80.25, 90., 62.];
    let plot = [14., 86., 120., 100.];
    let origin = [129.5, 142.25];
    let resize = |position| resize_geometry(origin, position, rect, plot, [48., 60.], 6.);
    assert_eq!(resize([134.5, 142.25]), Ok(None));
    assert_eq!(resize([132.5, 139.25]), Ok(Some([25.5, -5.75, 93., 60.])));
    assert_eq!(resize([500., -500.]), Ok(Some([25.5, -5.75, 120., 60.])));
    assert_eq!(resize_handle_distance(rect, [135., 146.75]), 10.);
}

pub struct LegendGrid {
    count: usize,
    columns: usize,
    rows: usize,
    fill_rows: bool,
    sample: f64,
    text_gap: f64,
    column_gap: f64,
    row_height: f64,
    padding: f64,
}

pub struct LegendPaintRun {
    pub hit: [f64; 4],
    pub text: [f64; 4],
    pub elide_width: f64,
    pub bar: [f64; 4],
    pub line: [[f64; 2]; 2],
    pub marker: [f64; 2],
}

pub fn replicate_keys(
    raw_keys: &[String],
    source_names: &[String],
    groups: &[Vec<String>],
) -> Vec<String> {
    let mut by_name = HashMap::<&str, Vec<&str>>::new();
    for (key, name) in raw_keys.iter().zip(source_names) {
        by_name.entry(name).or_default().push(key);
    }
    let mut keys = Vec::with_capacity(groups.len());
    for group in groups {
        let members: BTreeSet<_> = group
            .iter()
            .filter_map(|name| by_name.get(name.as_str()))
            .flatten()
            .copied()
            .collect();
        match members.len() {
            0 => return Vec::new(),
            1 => keys.push(members.first().unwrap().to_string()),
            _ => keys.push(legacy_replicate_key(members)),
        }
    }
    if keys.iter().collect::<HashSet<_>>().len() != keys.len() {
        return Vec::new();
    }
    keys
}

fn legacy_replicate_key(members: BTreeSet<&str>) -> String {
    // Existing saved orders and aliases key on Python's ASCII JSON representation.
    let mut key = String::from("[\"replicate\"");
    for member in members {
        key.push_str(", ");
        let quoted = serde_json::to_string(member).expect("a string is JSON serializable");
        for character in quoted.chars() {
            if character <= '~' {
                key.push(character);
            } else {
                for unit in character.encode_utf16(&mut [0; 2]) {
                    write!(key, "\\u{unit:04x}").expect("writing a String is infallible");
                }
            }
        }
    }
    key.push(']');
    key
}

impl LegendGrid {
    pub fn new(
        count: usize,
        [columns, rows]: [i64; 2],
        compact: bool,
        fill_rows: bool,
        font_height: f64,
        [sample, text_gap, column_gap, row_gap]: [f64; 4],
    ) -> Self {
        let mut columns = (columns.max(1) as usize).min(count.max(1));
        let mut rows = if columns == 1 {
            count.max(1)
        } else {
            (rows.max(1) as usize).max(count.div_ceil(columns))
        };
        if compact && !fill_rows {
            rows = rows.min(count.max(1));
            columns = count.div_ceil(rows).max(1);
        }
        Self {
            count,
            columns,
            rows,
            fill_rows,
            sample: sample.max(0.),
            text_gap,
            column_gap,
            row_height: (font_height.max(12.) + row_gap + if compact { 2. } else { 0. }).max(1.),
            padding: if compact { 4. } else { 5. },
        }
    }

    pub fn bounds(
        &self,
        [left, top, width, height]: [f64; 4],
        text_width: f64,
        at_left: bool,
        at_bottom: bool,
    ) -> [f64; 4] {
        let cell_width = self.sample + self.text_gap + text_width + 12.;
        let box_width = (width - 10.)
            .min(
                self.columns as f64 * cell_width
                    + (self.columns - 1) as f64 * self.column_gap
                    + 12.,
            )
            .max(1.);
        let box_height = self.rows as f64 * self.row_height + 2. * self.padding;
        let x = if at_left {
            left + 8.
        } else {
            left + width - box_width - 8.
        };
        let y = if at_bottom {
            top + height - box_height - 8.
        } else {
            top + 8.
        };
        [x, y, box_width, box_height]
    }

    pub fn runs(
        &self,
        [left, top, width, height]: [f64; 4],
        placed: bool,
    ) -> Vec<([f64; 4], [f64; 4])> {
        let cell_width = ((width - 12. - (self.columns - 1) as f64 * self.column_gap)
            / self.columns as f64)
            .max(if placed { 1. } else { 30. });
        let row_height = if placed {
            self.row_height
                .max((height - 2. * self.padding) / self.rows as f64)
        } else {
            self.row_height
        };
        (0..self.count)
            .map(|index| {
                let (row, col) = if self.fill_rows {
                    (index / self.columns, index % self.columns)
                } else {
                    (index % self.rows, index / self.rows)
                };
                let x = left + 6. + col as f64 * (cell_width + self.column_gap);
                let y = top + self.padding + row as f64 * row_height;
                let text = [
                    x + self.sample + self.text_gap,
                    y,
                    (cell_width - self.sample - self.text_gap).max(10.),
                    row_height,
                ];
                ([x, y, cell_width, row_height], text)
            })
            .collect()
    }

    pub fn paint_runs(&self, rect: [f64; 4], placed: bool) -> Vec<LegendPaintRun> {
        self.runs(rect, placed)
            .into_iter()
            .map(|(hit, text)| {
                let [x, y, _, height] = hit;
                let center = y + height / 2.;
                LegendPaintRun {
                    hit,
                    text,
                    elide_width: text[2],
                    bar: [x, center - 4., self.sample, 8.],
                    line: [[x, center], [x + self.sample, center]],
                    marker: [x + self.sample / 2., center],
                }
            })
            .collect()
    }
}

pub fn simple_count(count: usize, plot_height: f64, row_height: f64, styled: bool) -> usize {
    count.min((((plot_height - 20.) / row_height) as usize).max(if styled { 1 } else { 3 }))
}

pub fn simple_bounds(
    [left, top, width, _]: [f64; 4],
    text_width: f64,
    count: usize,
    row_height: f64,
    styled: bool,
    at_left: bool,
) -> [f64; 4] {
    let box_width = (width * if styled { 0.8 } else { 0.42 })
        .min((text_width + if styled { 44. } else { 34. }).max(86.));
    let x = if at_left {
        left + 5.
    } else {
        left + width - box_width - 10.
    };
    [x, top + 8., box_width, 8. + count as f64 * row_height]
}

pub fn simple_paint_runs(
    [left, top]: [f64; 2],
    width: f64,
    count: usize,
    row_height: f64,
    styled: bool,
) -> Vec<LegendPaintRun> {
    let text_offset = if styled { 34. } else { 26. };
    let elide_width = (width - if styled { text_offset + 4. } else { 32. }).max(20.);
    (0..count)
        .map(|index| {
            let y = top + 4. + index as f64 * row_height;
            let center = y + row_height * 0.5;
            LegendPaintRun {
                hit: [left + 4., y, width - 8., row_height],
                text: [left + text_offset, y, width - text_offset - 4., row_height],
                elide_width,
                bar: [left + 8., center - 4., 18., 8.],
                line: [[left + 8., center], [left + 22., center]],
                marker: [left + 15., center],
            }
        })
        .collect()
}

pub fn visible_origin(
    origin: [f64; 2],
    size: [f64; 2],
    viewport: [f64; 2],
    inset: f64,
) -> [f64; 2] {
    std::array::from_fn(|axis| {
        let maximum = inset.max(viewport[axis] - size[axis] - inset);
        inset.max(origin[axis].min(maximum))
    })
}

pub fn placed_origin(
    [left, top, width, height]: [f64; 4],
    size: [f64; 2],
    mut offset: [f64; 2],
    margins: [f64; 2],
    anchors: [i8; 2],
    viewport: [f64; 2],
    inset: f64,
) -> [f64; 2] {
    let span = [width, height];
    for axis in 0..2 {
        if margins[axis] < 0. {
            offset[axis] = if anchors[axis] > 0 {
                span[axis] - size[axis] - margins[axis]
            } else {
                margins[axis]
            };
        }
    }
    let origin = [left + offset[0], top + offset[1]];
    if margins.iter().any(|margin| *margin < 0.) {
        visible_origin(origin, size, viewport, inset)
    } else {
        origin
    }
}

pub fn reserve_gutters(
    [mut left, mut top, mut width, mut height]: [f64; 4],
    margins: [f64; 2],
    anchors: [i8; 2],
    viewport: [f64; 2],
) -> [f64; 4] {
    fn reserve(
        start: &mut f64,
        length: &mut f64,
        minimum: f64,
        margin: f64,
        anchor: i8,
        limit: f64,
    ) {
        if margin >= 0. {
            return;
        }
        let minimum = minimum.min(*length);
        let end = *start + *length;
        if anchor > 0 {
            *length = (*start + minimum).max(end.min(limit + margin)) - *start;
        } else if anchor < 0 {
            // Match the QRectF setLeft/setTop update order.
            let delta = (end - minimum).min(start.max(-margin)) - *start;
            *start += delta;
            *length -= delta;
        }
    }
    reserve(
        &mut left,
        &mut width,
        80.,
        margins[0],
        anchors[0],
        viewport[0],
    );
    reserve(
        &mut top,
        &mut height,
        60.,
        margins[1],
        anchors[1],
        viewport[1],
    );
    [left, top, width, height]
}

pub fn magnetic_axis(
    raw: f64,
    size: f64,
    span: f64,
    initial: f64,
    previous_side: Option<i32>,
    snap: Option<f64>,
    lines: &[f64],
) -> (f64, i32, Option<f64>, bool) {
    let maximum = (span - size).max(0.);
    let previous_side = previous_side.unwrap_or(if initial < 0. {
        -1
    } else if initial > maximum {
        1
    } else {
        0
    });
    let side = match previous_side {
        0 if raw < -12. => -1,
        0 if raw > maximum + 12. => 1,
        side if side < 0 && raw > 6. => 0,
        side if side > 0 && raw < maximum - 6. => 0,
        side => side,
    };
    let changed = side != previous_side;
    if side != 0 {
        let offset = if side < 0 { -size - 3. } else { span + 3. };
        return (offset, side, if changed { None } else { snap }, changed);
    }
    let value = raw.min(maximum).max(0.);
    if let Some(latched) = snap.filter(|latched| !changed && (value - latched).abs() <= 13.) {
        return (latched, side, Some(latched), changed);
    }
    let targets = lines
        .iter()
        .flat_map(|line| [*line, *line - size / 2., *line - size])
        .filter(|target| (0. ..=maximum).contains(target));
    let mut nearest = value;
    let mut closest = f64::INFINITY;
    for target in targets {
        let distance = (value - target).abs();
        if distance < closest {
            nearest = target;
            closest = distance;
        }
    }
    let snap = ((value - nearest).abs() <= 7.).then_some(nearest);
    (snap.unwrap_or(value), side, snap, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legend_pick_prefers_the_first_row_on_shared_edges() {
        let rows = [[3., 4., 0., 10.], [3., 4., 20., 10.], [3., 14., 20., 10.]];
        assert_eq!(pick_row(&rows, [3., 14.]), Some(1));
        assert_eq!(pick_row(&rows, [3., 14.0001]), Some(2));
        assert_eq!(pick_row(&rows, [23.0001, 14.]), None);
        assert_eq!(pick_row(&[[23., 14., -20., -10.]], [3., 4.]), Some(0));
    }

    #[test]
    fn replicate_keys_keep_saved_ascii_ids_and_reject_ambiguous_groups() {
        let raw = ["Z😀", "A\"\\\n", "Z😀", "Y\u{7f}"].map(str::to_owned);
        let names = ["member", "member", "other", "control"].map(str::to_owned);
        let group = vec!["other".into(), "member".into(), "control".into()];
        assert_eq!(
            replicate_keys(&raw, &names, &[group.clone(), vec!["other".into()]]),
            [
                r#"["replicate", "A\"\\\n", "Y\u007f", "Z\ud83d\ude00"]"#,
                "Z😀"
            ]
        );
        assert!(replicate_keys(&raw, &names, &[group.clone(), group]).is_empty());
        assert!(replicate_keys(&raw, &names, &[vec!["missing".into()]]).is_empty());
    }

    #[test]
    fn paint_runs_keep_the_distinct_elision_and_hit_rectangles() {
        let simple = simple_paint_runs([2., 3.], 100., 2, 18., false);
        let second = &simple[1];
        assert_eq!(second.hit, [6., 25., 92., 18.]);
        assert_eq!(second.text, [28., 25., 70., 18.]);
        assert_eq!(second.elide_width, 68.);
        assert_eq!(second.bar, [10., 30., 18., 8.]);
        assert_eq!(second.line, [[10., 34.], [24., 34.]]);
        assert_eq!(second.marker, [17., 34.]);

        let grid = LegendGrid::new(2, [2, 1], false, true, 12., [20., 4., 6., 0.]);
        let run = &grid.paint_runs([0., 0., 112., 22.], true)[0];
        assert_eq!(run.hit, [6., 5., 47., 12.]);
        assert_eq!(run.text, [30., 5., 23., 12.]);
        assert_eq!(run.bar, [6., 7., 20., 8.]);
        assert_eq!(run.line, [[6., 11.], [26., 11.]]);
        assert_eq!(run.marker, [16., 11.]);
    }

    #[test]
    fn compact_column_grid_resizes_cells_without_changing_fill_order() {
        let grid = LegendGrid::new(5, [3, 2], true, false, 10., [20., 4., 2., 0.]);
        let bounds = grid.bounds([10., 20., 400., 200.], 34., true, true);
        assert_eq!(bounds, [18., 176., 226., 36.]);
        let runs = grid.runs([0., 0., 312., 88.], true);
        assert_eq!(
            runs[0],
            ([6., 4., 296. / 3., 40.], [30., 4., 296. / 3. - 24., 40.])
        );
        assert_eq!(runs[1].0[1], 44.);
        assert_eq!(runs[2].0[1], 4.);
        assert_eq!(simple_count(6, 8., 20., false), 3);
    }

    #[test]
    fn magnetic_axis_keeps_the_first_tied_target_and_releases_outside() {
        assert_eq!(
            magnetic_axis(30., 10., 100., 20., None, None, &[32., 28.]),
            (32., 0, Some(32.), false)
        );
        assert_eq!(
            magnetic_axis(-13., 10., 100., 20., Some(0), Some(32.), &[32.]),
            (-13., -1, None, true)
        );
        assert_eq!(
            magnetic_axis(7., 10., 100., 20., Some(-1), None, &[32.]).1,
            0
        );
    }
}
