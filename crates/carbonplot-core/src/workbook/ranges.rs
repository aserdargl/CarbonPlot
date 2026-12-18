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

#[derive(Serialize)]
struct RangePresentation {
    #[serde(flatten)]
    marker: RangeMarker,
    text: String,
    inset: f64,
}

pub fn range_address([top, left, bottom, right]: [usize; 4]) -> String {
    fn cell(row: usize, mut column: usize) -> String {
        let mut letters = Vec::new();
        loop {
            letters.push(char::from(b'A' + (column % 26) as u8));
            if column < 26 {
                break;
            }
            column = column / 26 - 1;
        }
        let mut address: String = letters.into_iter().rev().collect();
        address.push_str(&(row as u128 + 1).to_string());
        address
    }

    format!("{}:{}", cell(top, left), cell(bottom, right))
}

pub fn visible_range_endpoints(
    bounds: &[[i32; 4]],
    rows: &[i32],
    columns: &[i32],
    dimensions: [i32; 2],
) -> Vec<Option<[[i32; 2]; 2]>> {
    fn edges(sections: &[i32], low: i32, high: i32) -> Option<[i32; 2]> {
        let mut matching = sections
            .iter()
            .copied()
            .filter(|section| (low..=high).contains(section));
        let first = matching.next()?;
        Some([first, matching.next_back().unwrap_or(first)])
    }

    bounds
        .iter()
        .map(|&[top, left, bottom, right]| {
            if bottom >= dimensions[0] || right >= dimensions[1] {
                return None;
            }
            let [first_row, last_row] = edges(rows, top, bottom)?;
            let [first_column, last_column] = edges(columns, left, right)?;
            Some([[first_row, first_column], [last_row, last_column]])
        })
        .collect()
}

pub fn ranges_at_cell(bounds: &[[i32; 4]], row: i32, column: i32) -> Vec<usize> {
    bounds
        .iter()
        .enumerate()
        .filter_map(|(index, &[top, left, bottom, right])| {
            ((top..=bottom).contains(&row) && (left..=right).contains(&column)).then_some(index)
        })
        .collect()
}

pub fn series_pick_bounds(
    ranges: &[[i32; 4]],
    single_cell: bool,
    language: &str,
) -> (Option<[i32; 4]>, bool, &'static str) {
    if ranges.is_empty() {
        return (None, true, "");
    }
    let turkish = language == "TR";
    let [bounds @ [top, left, bottom, right]] = ranges else {
        return (None, true, contiguous_range_message(turkish));
    };
    if top != bottom && left != right {
        return (None, true, contiguous_range_message(turkish));
    }
    if single_cell && (top != bottom || left != right) {
        let message = if turkish {
            "Seri adı için tek hücre seçin."
        } else {
            "Select one cell for the series name."
        };
        return (None, false, message);
    }
    (Some(*bounds), false, "")
}

fn contiguous_range_message(turkish: bool) -> &'static str {
    if turkish {
        "Tek bir satır veya sütun seçin."
    } else {
        "Select a single contiguous row or column."
    }
}

pub fn matrix_pick_bounds(ranges: &[[i32; 4]]) -> Option<[i32; 4]> {
    let bounds @ [top, left, bottom, right] = *ranges.first()?;
    (bottom > top && right > left).then_some(bounds)
}

impl RangeMarker {
    fn present(self, language: &str) -> RangePresentation {
        let turkish = language == "TR";
        let name = if self.name.is_empty() {
            let prefix = if turkish { "Seri" } else { "Series" };
            format!("{prefix} {}", self.series_index as u128 + 1)
        } else {
            self.name.clone()
        };
        let draft = match (self.draft, turkish) {
            (true, true) => " · Taslak",
            (true, false) => " · Draft",
            (false, _) => "",
        };
        let text = format!(
            "{name} · {} · {}{draft}",
            self.axis,
            range_address(self.bounds)
        );
        let inset = 0.5 + self.overlap.min(4) as f64;
        RangePresentation {
            marker: self,
            text,
            inset,
        }
    }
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
