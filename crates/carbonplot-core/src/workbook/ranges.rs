// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:316-431
// Source file SHA-256: 5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6
#[derive(Default, Deserialize)]
struct RangeSeries {
    #[serde(default)]
    name: String,
    x_range: Option<[usize; 4]>,
    y_range: Option<[usize; 4]>,
    x_sheet: Option<String>,
    y_sheet: Option<String>,
}

#[derive(Deserialize)]
struct RangeDraft {
    #[serde(flatten)]
    series: RangeSeries,
    index: Option<usize>,
}

#[derive(Default, Deserialize)]
struct RangeRequest {
    #[serde(default)]
    series: Vec<RangeSeries>,
    draft: Option<RangeDraft>,
}

#[derive(Serialize)]
struct RangeMarker {
    name: String,
    series_index: usize,
    axis: &'static str,
    sheet_id: String,
    bounds: [usize; 4],
    color: &'static str,
    fill_alpha: u8,
    border_width: f64,
    draft: bool,
    overlap: usize,
}

impl Document {
    fn range_markers(&self, request: RangeRequest) -> Vec<RangeMarker> {
        // Each series has its own X/Y pair; labels remain the identity when
        // palette colors repeat or several series share exactly the same cells.
        const PAIRS: [(&str, &str); 6] = [
            ("#2563eb", "#ea580c"),
            ("#0d9488", "#9333ea"),
            ("#0284c7", "#be185d"),
            ("#4f46e5", "#a16207"),
            ("#15803d", "#dc2626"),
            ("#0369a1", "#7e22ce"),
        ];
        let editing = request.draft.as_ref().and_then(|draft| draft.index);
        let next_index = request.series.len();
        let mut definitions: Vec<_> = request
            .series
            .into_iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != editing)
            .map(|(index, series)| (index, series, false))
            .collect();
        if let Some(draft) = request.draft {
            definitions.push((draft.index.unwrap_or(next_index), draft.series, true));
        }
        let mut markers: Vec<RangeMarker> = Vec::new();
        for (index, series, draft) in definitions {
            for (axis, bounds, identity, color) in [
                (
                    "X",
                    series.x_range,
                    series.x_sheet.as_ref(),
                    PAIRS[index % PAIRS.len()].0,
                ),
                (
                    "Y",
                    series.y_range,
                    series.y_sheet.as_ref(),
                    PAIRS[index % PAIRS.len()].1,
                ),
            ] {
                let Some(bounds) = bounds else {
                    continue;
                };
                let identity = identity.unwrap_or(&self.active);
                let Some(sheet) = self.sheets.iter().find(|sheet| &sheet.id == identity) else {
                    continue;
                };
                let [top, left, bottom, right] = bounds;
                if top > bottom
                    || left > right
                    || (top != bottom && left != right)
                    || bottom >= sheet.rows
                    || right >= sheet.columns
                {
                    continue;
                }
                let overlap = markers
                    .iter()
                    .filter(|marker| marker.sheet_id == *identity && marker.bounds == bounds)
                    .count();
                markers.push(RangeMarker {
                    name: series.name.trim().to_string(),
                    series_index: index,
                    axis,
                    sheet_id: identity.clone(),
                    bounds,
                    color,
                    fill_alpha: 32,
                    border_width: 0.5,
                    draft,
                    overlap,
                });
            }
        }
        markers
    }
}
