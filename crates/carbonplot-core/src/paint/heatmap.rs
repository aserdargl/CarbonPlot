use super::hairline::RasterImage;

/// Screen-space heatmap cells in painter order, with original matrix indices.
pub struct HeatmapCellLayout {
    pub physical: bool,
    pub rows: Vec<(usize, f64, f64)>,
    pub columns: Vec<(usize, f64, f64)>,
    uniform_cell: [f64; 2],
    plot: [f64; 4],
    reversed: [bool; 2],
}

type RasterAxis = Vec<(usize, f64, f64)>;

pub struct HeatmapRasterPlan {
    pub rows: RasterAxis,
    pub columns: RasterAxis,
}

fn axis_inside(cells: &[(usize, f64, f64)], extent: i32) -> bool {
    cells.iter().all(|&(_, start, span)| {
        start >= 1. && start + span > start && start + span <= f64::from(extent) - 1.
    })
}

pub fn rasterize(
    pixels: &mut [u8],
    extent: [i32; 2],
    rows: &[(usize, f64, f64)],
    columns: &[(usize, f64, f64)],
    colors: &[Vec<Option<u32>>],
    missing: u32,
    border: [u8; 3],
) -> bool {
    let [width, height] = extent;
    let Some(mut image) = RasterImage::new(pixels, extent, [0, 0, width, height]) else {
        return false;
    };
    if !axis_inside(rows, height) || !axis_inside(columns, width) {
        return false;
    }
    for &(row, top, height) in rows {
        let values = colors.get(row);
        for &(column, left, width) in columns {
            let color = values
                .and_then(|row| row.get(column).copied().flatten())
                .unwrap_or(missing)
                | 0xff00_0000;
            image.draw_heatmap_cell([left, top, width, height], color.to_le_bytes(), border);
        }
    }
    true
}

pub type HeatmapAxisLabel = (Option<f64>, f64, bool);

pub struct HeatmapLabels {
    pub font_size: u8,
    pub value_fits: bool,
    pub rows: Vec<HeatmapAxisLabel>,
    pub columns: Vec<HeatmapAxisLabel>,
}

pub fn value_label(value: f64, rgb: [u8; 3]) -> (String, bool) {
    (
        crate::numeric::display_value(value, 4),
        super::raster_colors::luminance(rgb) > 152.,
    )
}

pub struct HeatmapHitGeometry {
    pub source: [usize; 2],
    pub rect: [f64; 4],
    pub center: [f64; 2],
}

pub struct HeatmapColorbar {
    pub rect: [f64; 4],
    pub stops: Vec<f64>,
    pub labels: [([f64; 4], f64); 3],
}

pub fn colorbar(
    [left, top, width, height]: [f64; 4],
    [low, high]: [f64; 2],
    [log_low, log_high]: [f64; 2],
    log: bool,
    stop_count: usize,
    label_width: f64,
) -> Option<HeatmapColorbar> {
    let mid = if log {
        let exponent = 0.5 * (log_low + log_high);
        let mid = 10_f64.powf(exponent);
        if exponent.is_finite() && mid.is_infinite() {
            return None;
        }
        mid
    } else {
        0.5 * (low + high)
    };
    let x = left + width + 12.;
    let stops = (0..stop_count)
        .map(|index| index as f64 / stop_count.saturating_sub(1).max(1) as f64)
        .collect();
    let labels = std::array::from_fn(|index| {
        let y = top + [0., 0.5, 1.][index] * height;
        (
            [x + 12. + 4., y - 8., label_width, 16.],
            [high, mid, low][index],
        )
    });
    Some(HeatmapColorbar {
        rect: [x, top, 12., height],
        stops,
        labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversed_physical_cells_are_clipped_and_picked_in_painter_order() {
        let grid = HeatmapCellLayout::new(
            [10., 20., 80., 60.],
            [2, 3],
            [&[-0.25, 0.25, 0.5, 0.75], &[-1., 0.5, 2.]],
            [true, true],
            [true, false],
        )
        .unwrap();
        assert!(grid.physical);
        assert_eq!(grid.columns, [(2, 30., 50.), (1, 50., 70.), (0, 70., 90.)]);
        assert_eq!(grid.rows, [(0, 20., 50.), (1, 50., 80.)]);
        assert_eq!(grid.pick([50., 50.]), [(1, 1), (1, 0), (0, 1), (0, 0)]);
        assert_eq!(
            grid.containing_cells([50., 50.]).collect::<Vec<_>>(),
            [(1, 1), (1, 0), (0, 1), (0, 0)]
        );
        assert_eq!(
            grid.containing_cells([50.0001, 50.]).collect::<Vec<_>>(),
            [(1, 1), (0, 1)]
        );
        assert_eq!(grid.containing_cells([91., 50.]).next(), None);
        assert!(grid.pick([29.99, 50.]).is_empty());
    }

    #[test]
    fn categorical_geometry_keeps_uniform_spacing_and_original_indices() {
        let grid = HeatmapCellLayout::new(
            [10.5, 20.5, 90., 60.],
            [2, 3],
            [&[0., 1. / 3., 2. / 3., 1.], &[0., 0.5, 1.]],
            [false, false],
            [true, true],
        )
        .unwrap();
        assert!(!grid.physical);
        assert_eq!(
            grid.columns,
            [(2, 10.5, 40.5), (1, 40.5, 70.5), (0, 70.5, 100.5)]
        );
        assert_eq!(grid.rows, [(1, 20.5, 50.5), (0, 50.5, 80.5)]);
        assert!(grid.pick([f64::NAN, 50.]).is_empty());
        let hit = grid.hit_geometry(0, 1).unwrap();
        assert_eq!(hit.source, [1, 1]);
        assert_eq!(hit.rect, [40.5, 20.5, 30., 30.]);
        assert_eq!(hit.center, [55.5, 35.5]);
        assert!(grid.hit_geometry(2, 1).is_none());
    }

    #[test]
    fn logarithmic_colorbar_keeps_the_original_bounds_and_midpoint() {
        let bar = colorbar([10., 20., 90., 60.], [-5., 100.], [0., 2.], true, 5, 60.).unwrap();
        assert_eq!(bar.rect, [112., 20., 12., 60.]);
        assert_eq!(bar.stops, [0., 0.25, 0.5, 0.75, 1.]);
        assert_eq!(
            bar.labels,
            [
                ([128., 12., 60., 16.], 100.),
                ([128., 42., 60., 16.], 10.),
                ([128., 72., 60., 16.], -5.)
            ]
        );
    }

    #[test]
    fn labels_keep_cell_thresholds_and_hide_clipped_axis_centers() {
        let grid = HeatmapCellLayout::new(
            [0., 0., 100., 48.],
            [2, 2],
            [&[-0.5, 0.25, 1.], &[0., 0.25, 1.]],
            [true, true],
            [false, false],
        )
        .unwrap();
        let labels = grid.labels([&[-0.125, 0.625], &[0.125, 0.625]]).unwrap();
        assert_eq!(labels.font_size, 8);
        assert!(labels.value_fits);
        assert_eq!(
            labels.rows,
            [(Some(0.), 12., false), (Some(12.), 36., true)]
        );
        assert_eq!(labels.columns, [(None, 25., false), (Some(25.), 75., true)]);
        assert_eq!(value_label(1_234.25, [255; 3]), ("1,234".to_owned(), true));
        assert_eq!(value_label(f64::NAN, [0; 3]), ("—".to_owned(), false));
    }

    #[test]
    fn raster_plan_preserves_the_density_limit_and_paint_state() {
        let build = |columns| {
            let x: Vec<_> = (0..=columns).map(|i| i as f64 / columns as f64).collect();
            let y: Vec<_> = (0..=100).map(|i| i as f64 / 100.).collect();
            HeatmapCellLayout::new(
                [2., 2., 100., 100.],
                [100, columns],
                [&x, &y],
                [false; 2],
                [true; 2],
            )
            .unwrap()
        };
        assert!(build(99)
            .raster_plan([104, 104], false, false, true)
            .is_none());
        let layout = build(100);
        let plan = layout.raster_plan([104, 104], false, false, true).unwrap();
        assert_eq!(plan.rows[0], (99, 2., 1.));
        assert_eq!(plan.columns[99], (0, 101., 1.));
        assert!(layout.raster_plan([102, 104], false, false, true).is_none());
        assert!(layout.raster_plan([104, 104], true, false, true).is_none());
        assert!(layout.raster_plan([104, 104], false, true, true).is_none());
        assert!(layout
            .raster_plan([104, 104], false, false, false)
            .is_none());
    }
}

impl HeatmapCellLayout {
    pub fn new(
        plot: [f64; 4],
        shape: [usize; 2],
        edges: [&[f64]; 2],
        numeric: [bool; 2],
        reversed: [bool; 2],
    ) -> Option<Self> {
        let [rows, columns] = shape;
        let [x, y, width, height] = plot;
        if shape.contains(&0)
            || width <= 0.
            || height <= 0.
            || plot
                .iter()
                .chain(edges.into_iter().flatten())
                .any(|v| !v.is_finite())
            || edges[0].len().checked_sub(1) != Some(columns)
            || edges[1].len().checked_sub(1) != Some(rows)
        {
            return None;
        }
        let physical = [columns, rows]
            .into_iter()
            .enumerate()
            .any(|(axis, count)| {
                numeric[axis]
                    && edges[axis]
                        .iter()
                        .enumerate()
                        .any(|(i, edge)| (*edge - i as f64 / count as f64).abs() > 1e-12)
            });
        let cells = |axis: usize, count, origin, extent| {
            let width = extent / count as f64;
            (0..count)
                .filter_map(|visible| {
                    let index = if reversed[axis] {
                        count - 1 - visible
                    } else {
                        visible
                    };
                    if !physical {
                        return Some((
                            index,
                            origin + visible as f64 * width,
                            origin + (visible + 1) as f64 * width,
                        ));
                    }
                    let mut low = edges[axis][index];
                    let mut high = edges[axis][index + 1];
                    if reversed[axis] {
                        low = 1. - low;
                        high = 1. - high;
                    }
                    let start = origin + low.min(high).max(0.) * extent;
                    let end = origin + low.max(high).min(1.) * extent;
                    (start < end).then_some((index, start, end))
                })
                .collect()
        };
        Some(Self {
            physical,
            rows: cells(1, rows, y, height),
            columns: cells(0, columns, x, width),
            uniform_cell: [width / columns as f64, height / rows as f64],
            plot,
            reversed,
        })
    }

    pub fn labels(&self, centers: [&[f64]; 2]) -> Option<HeatmapLabels> {
        let axis_labels = |axis: usize, cells: &[(usize, f64, f64)], min_span: f64| {
            cells
                .iter()
                .map(|&(source, start, end)| {
                    let (position, span) = if self.physical {
                        let fraction = *centers[axis].get(source)?;
                        let fraction = if self.reversed[axis] {
                            1. - fraction
                        } else {
                            fraction
                        };
                        let span = end - start;
                        let position = (0. ..=1.)
                            .contains(&fraction)
                            .then(|| self.plot[axis] + fraction * self.plot[axis + 2] - span / 2.);
                        (position, span)
                    } else {
                        (Some(start), self.uniform_cell[axis])
                    };
                    Some((position, span, span >= min_span))
                })
                .collect::<Option<Vec<HeatmapAxisLabel>>>()
        };
        let rows = axis_labels(1, &self.rows, 18.)?;
        let columns = axis_labels(0, &self.columns, 28.)?;
        Some(HeatmapLabels {
            font_size: if self.uniform_cell.into_iter().all(|span| span >= 28.) {
                9
            } else {
                8
            },
            value_fits: rows.iter().any(|item| item.2) && columns.iter().any(|item| item.2),
            rows,
            columns,
        })
    }

    pub fn raster_plan(
        &self,
        [width, height]: [i32; 2],
        eager_hits: bool,
        value_labels: bool,
        plain_surface: bool,
    ) -> Option<HeatmapRasterPlan> {
        if eager_hits
            || value_labels
            || !plain_surface
            || self.rows.len().saturating_mul(self.columns.len()) < 10_000
        {
            return None;
        }
        let axis = |index, cells: &[(usize, f64, f64)]| -> RasterAxis {
            cells
                .iter()
                .map(|&(source, start, end)| {
                    let span = if self.physical {
                        end - start
                    } else {
                        self.uniform_cell[index]
                    };
                    (source, start, span)
                })
                .collect()
        };
        let rows = axis(1, &self.rows);
        let columns = axis(0, &self.columns);
        if !axis_inside(&rows, height) || !axis_inside(&columns, width) {
            return None;
        }
        Some(HeatmapRasterPlan { rows, columns })
    }

    pub fn hit_geometry(&self, row: usize, column: usize) -> Option<HeatmapHitGeometry> {
        let &(source_row, top, bottom) = self.rows.get(row)?;
        let &(source_column, left, right) = self.columns.get(column)?;
        let [width, height] = if self.physical {
            [right - left, bottom - top]
        } else {
            self.uniform_cell
        };
        Some(HeatmapHitGeometry {
            source: [source_row, source_column],
            rect: [left, top, width, height],
            center: [left + width * 0.5, top + height * 0.5],
        })
    }

    pub fn pick(&self, [x, y]: [f64; 2]) -> Vec<(usize, usize)> {
        if !x.is_finite() || !y.is_finite() {
            return Vec::new();
        }
        let row = self.rows.partition_point(|cell| cell.1 <= y).checked_sub(1);
        let column = self
            .columns
            .partition_point(|cell| cell.1 <= x)
            .checked_sub(1);
        super::heatmap_neighbors(row, column)
    }

    /// Filter the candidates against the actual painted rectangles in reverse draw order.
    pub fn containing_cells(&self, [x, y]: [f64; 2]) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.pick([x, y]).into_iter().filter(move |&(row, column)| {
            let Some(hit) = self.hit_geometry(row, column) else {
                return false;
            };
            let [left, top, width, height] = hit.rect;
            width > 0.
                && height > 0.
                && (left..=left + width).contains(&x)
                && (top..=top + height).contains(&y)
        })
    }
}
