#![allow(clippy::collapsible_if)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot.rs:3-875
// Source file SHA-256: c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Deserialize)]
struct AnalyzeRequest {
    #[serde(default)]
    manual_series: Option<Vec<ManualSeries>>,
    #[serde(default)]
    sheet_cells: HashMap<String, Vec<Vec<String>>>,
    #[serde(default)]
    cells: Vec<Vec<String>>,
    #[serde(default)]
    selected_range: Option<[usize; 4]>,
    #[serde(default = "default_exclude_totals")]
    exclude_totals: bool,
    #[serde(default)]
    block_index: usize,
    #[serde(default = "default_auto")]
    header_mode: String,
    #[serde(default = "default_orientation")]
    orientation: String,
    #[serde(default = "default_auto")]
    x_mode: String,
    #[serde(default = "default_raw")]
    normalization: String,
    #[serde(default)]
    disabled_series: Vec<String>,
    #[serde(default = "default_smooth_samples")]
    smooth_samples: usize,
    #[serde(default = "default_lang")]
    lang: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ManualSeries {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    name: String,
    // Binding policy is resolved by CarbonPlotLayout before numerical preparation.
    // Retain its host metadata explicitly; legacy pairs have no source marker.
    #[serde(default)]
    x_source: String,
    #[serde(default)]
    x_sheet: Option<String>,
    #[serde(default)]
    y_sheet: Option<String>,
    #[serde(default)]
    x_range: Option<[usize; 4]>,
    #[serde(default)]
    y_range: Option<[usize; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pivot: Option<PivotSeries>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PivotSeries {
    selected_range: Option<[usize; 4]>,
    block_index: usize,
    header_mode: String,
    orientation: String,
    x_mode: String,
    exclude_totals: bool,
    source_index: usize,
}

pub fn range_text(cells: &[Vec<String>], range: [usize; 4]) -> Option<Vec<String>> {
    let [top, left, bottom, right] = range;
    if top > bottom || left > right || (top != bottom && left != right) {
        return None;
    }
    let mut values = Vec::new();
    for row in cells.get(top..=bottom)? {
        for cell in row.get(left..=right)? {
            if cell.trim().is_empty() {
                return None;
            }
            values.push(cell.trim().to_string());
        }
    }
    Some(values)
}

fn range_values(cells: &[Vec<String>], range: [usize; 4]) -> Option<Vec<f64>> {
    range_text(cells, range)?
        .iter()
        .map(|cell| parse_pure_number(cell))
        .collect()
}

fn analyze_manual_series(mut req: AnalyzeRequest) -> AnalyzeResponse {
    let definitions = req.manual_series.take().unwrap_or_default();
    let tr = !req.lang.eq_ignore_ascii_case("EN");
    let mut result = empty_response("");
    result.x_is_numeric = true;
    result.suggested_x_label = "X".into();
    result.suggested_y_label = infer_y_axis_label("Y", &req.normalization, &req.lang);
    let mut names = HashSet::new();
    let mut positions = HashMap::new();
    let mut pivots = HashMap::new();
    result.series_definitions = definitions
        .iter()
        .map(|definition| serde_json::to_value(definition).unwrap())
        .collect();
    for definition in definitions {
        let name = definition.name.trim();
        if name.is_empty()
            || !names.insert(name.to_string())
            || !["", "shared", "series"].contains(&definition.x_source.as_str())
        {
            let mut error = empty_response(if tr {
                "Benzersiz bir seri adı seçin."
            } else {
                "Choose a unique series name."
            });
            error.ok = false;
            return error;
        }
        let prepared = if let Some(pivot) = &definition.pivot {
            let mut key = pivot.clone();
            key.source_index = 0;
            let key = serde_json::to_string(&(&definition.y_sheet, key)).unwrap();
            let base = pivots.entry(key).or_insert_with(|| {
                let cells = definition
                    .y_sheet
                    .as_ref()
                    .and_then(|id| req.sheet_cells.get(id))
                    .unwrap_or(&req.cells);
                analyze_matrix(AnalyzeRequest {
                    manual_series: None,
                    sheet_cells: HashMap::new(),
                    cells: cells.clone(),
                    selected_range: pivot.selected_range,
                    block_index: pivot.block_index,
                    header_mode: pivot.header_mode.clone(),
                    orientation: pivot.orientation.clone(),
                    x_mode: pivot.x_mode.clone(),
                    exclude_totals: pivot.exclude_totals,
                    normalization: req.normalization.clone(),
                    disabled_series: vec![],
                    smooth_samples: req.smooth_samples,
                    lang: req.lang.clone(),
                })
            });
            let index = base.series_definitions.iter().position(|binding| {
                binding["pivot"]["source_index"].as_u64() == Some(pivot.source_index as u64)
            });
            if definition
                .y_sheet
                .as_ref()
                .is_some_and(|id| !req.sheet_cells.contains_key(id))
                || index.is_none()
            {
                let mut error = empty_response(if tr {
                    "Serinin kaynak satırı veya sütunu artık yok."
                } else {
                    "The source row or column for this series no longer exists."
                });
                error.ok = false;
                return error;
            }
            let mut prepared = empty_response("");
            prepared.x_is_numeric = base.x_is_numeric;
            prepared.x_unit = base.x_unit.clone();
            prepared.x_prefix = base.x_prefix.clone();
            prepared.suggested_title = base.suggested_title.clone();
            prepared.suggested_x_label = base.suggested_x_label.clone();
            prepared.suggested_y_label = base.suggested_y_label.clone();
            prepared.x_categories = base.x_categories.clone();
            prepared.x_positions = base.x_positions.clone();
            let mut series = base.series[index.unwrap()].clone();
            series.name = name.to_string();
            series.enabled = !req.disabled_series.iter().any(|disabled| disabled == name);
            prepared.series.push(series);
            prepared
        } else {
            let x_cells = definition
                .x_sheet
                .as_ref()
                .map_or(Some(&req.cells), |id| req.sheet_cells.get(id));
            let y_cells = definition
                .y_sheet
                .as_ref()
                .map_or(Some(&req.cells), |id| req.sheet_cells.get(id));
            let xs = x_cells.and_then(|cells| {
                definition
                    .x_range
                    .and_then(|range| range_text(cells, range))
            });
            let ys = y_cells.and_then(|cells| {
                definition
                    .y_range
                    .and_then(|range| range_values(cells, range))
            });
            let valid =
                matches!((&xs, &ys), (Some(x), Some(y)) if !x.is_empty() && x.len() == y.len());
            if !valid {
                let mut error = empty_response(if tr {
                    "Benzersiz bir seri adı ve aynı uzunlukta tek satır/sütun X ve Y aralıkları seçin. X hücreleri dolu, Y hücreleri sayısal olmalı; Y başlığını seçmeyin."
                } else {
                    "Choose a unique series name and equal-length X/Y ranges in a single row or column. X labels must be nonempty and Y values numeric, without the Y header."
                });
                error.ok = false;
                return error;
            }
            let xs = xs.unwrap();
            let ys = ys.unwrap();
            let quantities: Option<Vec<ParsedHeaderQuantity>> =
                xs.iter().map(|x| parse_header_quantity(x)).collect();
            let numeric_x = quantities.as_ref().is_some_and(|values| {
                values.iter().all(|q| {
                    !(q.attached_alpha_prefix && q.unit.is_empty())
                        && q.unit.eq_ignore_ascii_case(&values[0].unit)
                        && q.prefix.eq_ignore_ascii_case(&values[0].prefix)
                })
            });
            // Reuse the scientific preparation pipeline separately for each explicit
            // pair. In particular, first-value normalization uses its own source order.
            let mut header = vec!["X".to_string()];
            header.extend(xs.iter().map(ToString::to_string));
            let mut values = vec![name.to_string()];
            values.extend(ys.iter().map(ToString::to_string));
            analyze_matrix(AnalyzeRequest {
                manual_series: None,
                sheet_cells: HashMap::new(),
                cells: vec![header, values],
                selected_range: None,
                exclude_totals: false,
                block_index: 0,
                header_mode: "single_header".into(),
                orientation: "rows_as_series".into(),
                x_mode: if numeric_x { "numeric" } else { "categorical" }.into(),
                normalization: req.normalization.clone(),
                disabled_series: req.disabled_series.clone(),
                smooth_samples: req.smooth_samples,
                lang: req.lang.clone(),
            })
        };
        if result.series.is_empty() {
            result.x_is_numeric = prepared.x_is_numeric;
            result.x_unit = prepared.x_unit.clone();
            result.x_prefix = prepared.x_prefix.clone();
            result.suggested_x_label = prepared.suggested_x_label.clone();
            result.suggested_title = prepared.suggested_title.clone();
            result.suggested_y_label = prepared.suggested_y_label.clone();
            if definition.pivot.is_some() {
                for (index, (label, value)) in prepared
                    .x_categories
                    .iter()
                    .zip(&prepared.x_positions)
                    .enumerate()
                {
                    let key = if prepared.x_is_numeric {
                        (if *value == 0.0 { 0 } else { value.to_bits() }).to_string()
                    } else {
                        label.clone()
                    };
                    positions.insert(key, index);
                    result.x_categories.push(label.clone());
                    result.x_positions.push(*value);
                }
            }
        } else if result.x_is_numeric != prepared.x_is_numeric
            || !result.x_unit.eq_ignore_ascii_case(&prepared.x_unit)
            || !result.x_prefix.eq_ignore_ascii_case(&prepared.x_prefix)
        {
            let mut error = empty_response(if tr {
                "Aynı grafikteki X aralıklarının türü ve birimi uyumlu olmalı."
            } else {
                "X ranges in one chart must use compatible types and units."
            });
            error.ok = false;
            return error;
        }
        let preserve_pivot_columns = definition.pivot.is_some()
            && result.x_categories == prepared.x_categories
            && result.x_positions == prepared.x_positions;
        for mut series in prepared.series {
            for point in &mut series.points {
                if preserve_pivot_columns {
                    continue;
                }
                let key = if result.x_is_numeric {
                    (if point.x == 0.0 { 0 } else { point.x.to_bits() }).to_string()
                } else {
                    point.x_label.clone()
                };
                let index = *positions.entry(key).or_insert_with(|| {
                    result.x_positions.push(if result.x_is_numeric {
                        point.x
                    } else {
                        result.x_positions.len() as f64
                    });
                    result.x_categories.push(point.x_label.clone());
                    result.x_positions.len() - 1
                });
                if index != point.col_index && result.x_is_numeric {
                    point.replicate_index = Some(point.col_index);
                }
                point.col_index = index;
                if !result.x_is_numeric {
                    point.x = index as f64;
                }
            }
            if !result.x_is_numeric {
                series.points.sort_by_key(|point| point.col_index);
                let xs: Vec<f64> = series.points.iter().map(|point| point.x).collect();
                let ys: Vec<f64> = series.points.iter().map(|point| point.y).collect();
                series.smooth_points = monotone_pchip_curve(&xs, &ys, req.smooth_samples);
            }
            result.series.push(series);
        }
    }
    let active: Vec<f64> = result
        .series
        .iter()
        .filter(|s| s.enabled)
        .flat_map(|s| s.points.iter().map(|p| p.y))
        .collect();
    result.empty = active.is_empty();
    result.kpi = KpiOutput {
        total_series: result.series.len(),
        active_series: result.series.iter().filter(|s| s.enabled).count(),
        point_count: active.len(),
        min: active.iter().copied().reduce(f64::min),
        max: active.iter().copied().reduce(f64::max),
        mean: if active.is_empty() {
            None
        } else {
            Some(active.iter().sum::<f64>() / active.len() as f64)
        },
        min_positive: active.iter().copied().filter(|v| *v > 0.0).reduce(f64::min),
        non_positive_count: active.iter().filter(|v| **v <= 0.0).count(),
    };
    // A heatmap requires one value for each series/X coordinate. Repeated X
    // measurements remain intact for XY charts; their heatmap is unavailable.
    let repeated_x = result.series.iter().any(|s| {
        let mut seen = HashSet::new();
        s.points.iter().any(|p| !seen.insert(p.col_index))
    });
    if !repeated_x {
        result.heatmap.col_labels = result.x_categories.clone();
        for series in result.series.iter().filter(|s| s.enabled) {
            let mut row = vec![None; result.x_positions.len()];
            let mut raw = row.clone();
            for point in &series.points {
                row[point.col_index] = Some(point.y);
                raw[point.col_index] = Some(point.raw_y);
            }
            result.heatmap.row_labels.push(series.name.clone());
            result.heatmap.cells.push(row);
            result.heatmap.raw_cells.push(raw);
        }
        result.heatmap.min = result.kpi.min.unwrap_or(0.0);
        result.heatmap.max = result.kpi.max.unwrap_or(1.0);
    }
    result
}

fn default_exclude_totals() -> bool {
    true
}

// Exact labels only: never mistake a material name containing "total" for a total.
fn is_pivot_total(label: &str) -> bool {
    let normalized = label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    matches!(
        normalized.as_str(),
        "grand total" | "total" | "genel toplam" | "toplam"
    )
}

fn default_auto() -> String {
    "auto".to_string()
}

fn default_orientation() -> String {
    "rows_as_series".to_string()
}

fn default_raw() -> String {
    "raw".to_string()
}

fn default_smooth_samples() -> usize {
    56
}

fn default_lang() -> String {
    "TR".to_string()
}

#[derive(Debug, Clone, Serialize)]
struct BlockSummary {
    index: usize,
    label: String,
    row_start: usize,
    row_end: usize,
    col_start: usize,
    col_end: usize,
}

#[derive(Debug, Clone, Serialize)]
struct ActiveBlockLayout {
    index: usize,
    row_offset: usize,
    col_offset: usize,
    height: usize,
    width: usize,
    banner_row: Option<usize>,
    header_row: Option<usize>,
    data_start_row: usize,
    label_col: usize,
}

#[derive(Debug, Clone, Serialize)]
struct PlotPoint {
    x: f64,
    y: f64,
    raw_y: f64,
    x_label: String,
    col_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    replicate_index: Option<usize>,
    share_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
struct SeriesOutput {
    name: String,
    enabled: bool,
    points: Vec<PlotPoint>,
    smooth_points: Vec<[f64; 2]>,
    min_y: Option<f64>,
    max_y: Option<f64>,
    sum_y: f64,
}

#[derive(Debug, Clone, Serialize)]
struct HeatmapOutput {
    row_labels: Vec<String>,
    col_labels: Vec<String>,
    cells: Vec<Vec<Option<f64>>>,
    raw_cells: Vec<Vec<Option<f64>>>,
    min: f64,
    max: f64,
}

#[derive(Debug, Clone, Serialize)]
struct KpiOutput {
    total_series: usize,
    active_series: usize,
    point_count: usize,
    min: Option<f64>,
    max: Option<f64>,
    mean: Option<f64>,
    min_positive: Option<f64>,
    non_positive_count: usize,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyzeResponse {
    excluded_total_rows: usize,
    excluded_total_columns: usize,
    ok: bool,
    empty: bool,
    message: String,
    blocks: Vec<BlockSummary>,
    active_block: Option<ActiveBlockLayout>,
    banner: String,
    corner: String,
    x_is_numeric: bool,
    x_unit: String,
    x_prefix: String,
    suggested_title: String,
    suggested_x_label: String,
    suggested_y_label: String,
    x_categories: Vec<String>,
    x_positions: Vec<f64>,
    series: Vec<SeriesOutput>,
    series_definitions: Vec<serde_json::Value>,
    heatmap: HeatmapOutput,
    kpi: KpiOutput,
}

fn is_pandas_unnamed(text: &str) -> bool {
    let trimmed = text.trim();
    if let Some(rest) = trimmed
        .strip_prefix("Unnamed:")
        .or_else(|| trimmed.strip_prefix("unnamed:"))
    {
        let digits = rest.trim();
        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
    } else {
        false
    }
}

fn clean_header_cell(text: &str) -> String {
    let t = text.trim();
    if is_pandas_unnamed(t) {
        String::new()
    } else {
        t.to_string()
    }
}

fn parse_pure_number(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "-" || trimmed == "—" || trimmed.eq_ignore_ascii_case("nan")
    {
        return None;
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if let Ok(v) = compact.parse::<f64>() {
        if v.is_finite() {
            return Some(v);
        }
    }
    // Support European decimal comma when no dot is present (e.g. "12,5")
    // or thousands comma when dot is present (e.g. "2,649.5").
    let comma_count = compact.chars().filter(|&c| c == ',').count();
    let dot_count = compact.chars().filter(|&c| c == '.').count();
    let normalized = if comma_count == 1 && dot_count == 0 {
        compact.replace(',', ".")
    } else if comma_count >= 1 && dot_count == 1 {
        compact.replace(',', "")
    } else {
        return None;
    };
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[derive(Debug, Clone)]
struct ParsedHeaderQuantity {
    prefix: String,
    attached_alpha_prefix: bool,
    value: f64,
    unit: String,
}

/// Extract `(prefix, value, unit)` from header tokens such as:
/// `"300K"`, `"600 K"`, `"-25 °C"`, `"1.5 MPa"`, `"Step 10"`, `"T = 300 K"`.
fn parse_header_quantity(label: &str) -> Option<ParsedHeaderQuantity> {
    let s = label.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(v) = parse_pure_number(s) {
        return Some(ParsedHeaderQuantity {
            prefix: String::new(),
            attached_alpha_prefix: false,
            value: v,
            unit: String::new(),
        });
    }

    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut num_start = None;
    for i in 0..len {
        let b = bytes[i];
        if b.is_ascii_digit() {
            if i > 0 && (bytes[i - 1] == b'-' || bytes[i - 1] == b'+') {
                // Only attach sign when preceded by start, whitespace, '=', '(', or ':'
                if i == 1
                    || bytes[i - 2].is_ascii_whitespace()
                    || matches!(bytes[i - 2], b'=' | b':' | b'(')
                {
                    num_start = Some(i - 1);
                } else {
                    num_start = Some(i);
                }
            } else {
                num_start = Some(i);
            }
            break;
        }
    }
    let start = num_start?;
    let raw_prefix = &s[..start];
    // Reject if prefix contains something odd; prefix has no digits by construction.
    let prefix_trimmed = raw_prefix.trim().to_string();
    let attached_alpha_prefix = !prefix_trimmed.is_empty()
        && raw_prefix
            .chars()
            .last()
            .map(|c| c.is_alphabetic())
            .unwrap_or(false);

    // Scan numeric body: [+-]?\d+([.,]\d+)?([eE][+-]?\d+)?
    let mut idx = start;
    if idx < len && (bytes[idx] == b'+' || bytes[idx] == b'-') {
        idx += 1;
    }
    let int_start = idx;
    while idx < len && bytes[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx == int_start {
        return None;
    }
    if idx < len && (bytes[idx] == b'.' || bytes[idx] == b',') {
        if idx + 1 < len && bytes[idx + 1].is_ascii_digit() {
            idx += 1;
            while idx < len && bytes[idx].is_ascii_digit() {
                idx += 1;
            }
        }
    }
    // Scientific exponent only if followed by optional sign + digits
    if idx < len && (bytes[idx] == b'e' || bytes[idx] == b'E') {
        let mut exp_idx = idx + 1;
        if exp_idx < len && (bytes[exp_idx] == b'+' || bytes[exp_idx] == b'-') {
            exp_idx += 1;
        }
        let exp_digits_start = exp_idx;
        while exp_idx < len && bytes[exp_idx].is_ascii_digit() {
            exp_idx += 1;
        }
        if exp_idx > exp_digits_start {
            idx = exp_idx;
        }
    }

    let num_slice = &s[start..idx];
    let value = parse_pure_number(num_slice)?;
    let suffix = s[idx..].trim();

    // Reject multi-number tokens like dates "2024-05" or dimensions "10x20"
    // while allowing standard unit exponents like "m/s2", "mm^2", "cm3", "1/s".
    if !suffix.is_empty() {
        let first_suffix_char = suffix.chars().next().unwrap_or(' ');
        if matches!(first_suffix_char, '-' | '/' | ':' | 'x' | 'X' | '*')
            && suffix[1..]
                .trim_start()
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
        {
            return None;
        }
    }

    let clean_unit = suffix
        .trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')'))
        .trim()
        .to_string();

    Some(ParsedHeaderQuantity {
        prefix: prefix_trimmed,
        attached_alpha_prefix,
        value,
        unit: clean_unit,
    })
}

#[derive(Debug, Clone)]
struct RawBlock {
    row_offset: usize,
    col_offset: usize,
    grid: Vec<Vec<String>>,
}

fn split_blocks(cells: &[Vec<String>]) -> Vec<RawBlock> {
    if cells.is_empty() {
        return Vec::new();
    }
    let max_cols = cells.iter().map(|r| r.len()).max().unwrap_or(0);
    if max_cols == 0 {
        return Vec::new();
    }

    let mut blocks = Vec::new();
    let mut r = 0;
    while r < cells.len() {
        let row_non_empty = cells[r].iter().any(|c| !clean_header_cell(c).is_empty());
        if !row_non_empty {
            r += 1;
            continue;
        }
        let start_r = r;
        while r < cells.len() && cells[r].iter().any(|c| !clean_header_cell(c).is_empty()) {
            r += 1;
        }
        let end_r = r; // exclusive

        // Find non-empty column bounds inside [start_r..end_r]
        let mut min_c = max_cols;
        let mut max_c = 0usize;
        let mut any_cell = false;
        for row in &cells[start_r..end_r] {
            for (c_idx, val) in row.iter().enumerate() {
                if !clean_header_cell(val).is_empty() {
                    min_c = min_c.min(c_idx);
                    max_c = max_c.max(c_idx + 1);
                    any_cell = true;
                }
            }
        }
        if any_cell && (end_r - start_r) >= 2 && (max_c - min_c) >= 2 {
            let mut sub = Vec::with_capacity(end_r - start_r);
            for row in &cells[start_r..end_r] {
                let mut out_row = Vec::with_capacity(max_c - min_c);
                for c_idx in min_c..max_c {
                    let v = row
                        .get(c_idx)
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    out_row.push(v);
                }
                sub.push(out_row);
            }
            blocks.push(RawBlock {
                row_offset: start_r,
                col_offset: min_c,
                grid: sub,
            });
        }
    }
    blocks
}

struct HeaderLayout {
    banner_row: Option<usize>,
    header_row: Option<usize>,
    data_start_row: usize,
    banner_text: String,
    corner_text: String,
}

fn detect_headers(grid: &[Vec<String>], mode: &str) -> HeaderLayout {
    let rows = grid.len();
    let cols = grid.first().map(|r| r.len()).unwrap_or(0);
    if rows < 2 || cols < 2 {
        return HeaderLayout {
            banner_row: None,
            header_row: None,
            data_start_row: 0,
            banner_text: String::new(),
            corner_text: String::new(),
        };
    }

    match mode {
        "none" => {
            return HeaderLayout {
                banner_row: None,
                header_row: None,
                data_start_row: 0,
                banner_text: String::new(),
                corner_text: String::new(),
            };
        }
        "single_header" => {
            let corner = clean_header_cell(&grid[0][0]);
            return HeaderLayout {
                banner_row: None,
                header_row: Some(0),
                data_start_row: 1,
                banner_text: String::new(),
                corner_text: corner,
            };
        }
        "banner_and_header" if rows >= 3 => {
            let banner = extract_banner_text(&grid[0]);
            let corner = clean_header_cell(&grid[1][0]);
            return HeaderLayout {
                banner_row: Some(0),
                header_row: Some(1),
                data_start_row: 2,
                banner_text: banner,
                corner_text: corner,
            };
        }
        _ => {}
    }

    // Automatic detection
    if rows >= 3 {
        let r0_clean: Vec<String> = grid[0].iter().map(|c| clean_header_cell(c)).collect();
        let r1_clean: Vec<String> = grid[1].iter().map(|c| clean_header_cell(c)).collect();
        let r0_non_empty: Vec<&str> = r0_clean
            .iter()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .collect();
        let r0_distinct: HashSet<String> = r0_non_empty.iter().map(|s| s.to_lowercase()).collect();
        let r1_non_empty_count = r1_clean.iter().filter(|s| !s.is_empty()).count();
        let r0_tail_numbers = grid[0][1..]
            .iter()
            .filter(|c| parse_pure_number(&clean_header_cell(c)).is_some())
            .count();
        let r1_tail_numbers = grid[1][1..]
            .iter()
            .filter(|c| parse_pure_number(&clean_header_cell(c)).is_some())
            .count();
        let r2_tail_numbers = grid[2][1..]
            .iter()
            .filter(|c| parse_pure_number(c).is_some())
            .count();

        // Case 1: Single distinct title in row 0 (merged cell or single title cell like "Dislocation")
        // while row 1 has multiple column headers and row 2+ has data.
        let single_banner = r0_distinct.len() == 1
            && r0_tail_numbers == 0
            && r1_non_empty_count >= 2
            && (r2_tail_numbers >= 1 || rows > 3);

        // Case 2: Sparse title row (fewer filled cells than row 1) with non-numeric header row 1
        // and numeric body starting at row 2.
        let two_tier_header = !r0_non_empty.is_empty()
            && r0_non_empty.len() < r1_non_empty_count
            && r0_tail_numbers == 0
            && r1_tail_numbers == 0
            && r2_tail_numbers >= 1;

        if single_banner || two_tier_header {
            return HeaderLayout {
                banner_row: Some(0),
                header_row: Some(1),
                data_start_row: 2,
                banner_text: extract_banner_text(&grid[0]),
                corner_text: r1_clean.first().cloned().unwrap_or_default(),
            };
        }
    }

    // Check if row 0 is a single column-header row vs pure headless numeric matrix
    let r0_c0 = clean_header_cell(&grid[0][0]);
    let r0_all_pure_numbers = grid[0]
        .iter()
        .all(|c| parse_pure_number(&clean_header_cell(c)).is_some());
    let r1_all_pure_numbers = grid[1]
        .iter()
        .all(|c| parse_pure_number(&clean_header_cell(c)).is_some());

    if r0_all_pure_numbers && r1_all_pure_numbers && !r0_c0.is_empty() {
        HeaderLayout {
            banner_row: None,
            header_row: None,
            data_start_row: 0,
            banner_text: String::new(),
            corner_text: String::new(),
        }
    } else {
        HeaderLayout {
            banner_row: None,
            header_row: Some(0),
            data_start_row: 1,
            banner_text: String::new(),
            corner_text: r0_c0,
        }
    }
}

fn extract_banner_text(row: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for cell in row {
        let c = clean_header_cell(cell);
        if !c.is_empty()
            && !parts
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&c))
        {
            parts.push(c);
        }
    }
    parts.join(" · ")
}

/// Fritsch-Carlson monotone piecewise cubic Hermite interpolation (PCHIP).
/// Guarantees no overshoot beyond data extrema (e.g. dislocation counts never dip below 0).
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot.rs:876-1702
// Source file SHA-256: c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2
fn monotone_pchip_curve(xs: &[f64], ys: &[f64], num_samples: usize) -> Vec<[f64; 2]> {
    let n = xs.len().min(ys.len());
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![[xs[0], ys[0]]];
    }
    if n == 2 || num_samples < 4 {
        return vec![[xs[0], ys[0]], [xs[n - 1], ys[n - 1]]];
    }
    // Ensure strictly increasing x for PCHIP
    for i in 0..n - 1 {
        if xs[i + 1] <= xs[i] + 1e-12 {
            return xs.iter().zip(ys.iter()).map(|(&x, &y)| [x, y]).collect();
        }
    }

    let mut h = Vec::with_capacity(n - 1);
    let mut delta = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let dx = xs[i + 1] - xs[i];
        h.push(dx);
        delta.push((ys[i + 1] - ys[i]) / dx);
    }

    let mut d = vec![0.0; n];
    // Interior slopes (weighted harmonic mean when same sign, else 0)
    for i in 1..n - 1 {
        if delta[i - 1] * delta[i] > 0.0 {
            let w1 = 2.0 * h[i] + h[i - 1];
            let w2 = h[i] + 2.0 * h[i - 1];
            d[i] = (w1 + w2) / (w1 / delta[i - 1] + w2 / delta[i]);
        } else {
            d[i] = 0.0;
        }
    }

    // Endpoint slopes with Fritsch-Carlson monotonicity clamp
    let end_slope = |h0: f64, h1: f64, del0: f64, del1: f64| -> f64 {
        let mut s = ((2.0 * h0 + h1) * del0 - h0 * del1) / (h0 + h1);
        if s * del0 <= 0.0 {
            s = 0.0;
        } else if del0 * del1 <= 0.0 && s.abs() > 3.0 * del0.abs() {
            s = 3.0 * del0;
        }
        s
    };
    d[0] = end_slope(h[0], h[1], delta[0], delta[1]);
    d[n - 1] = end_slope(h[n - 2], h[n - 3], delta[n - 2], delta[n - 3]);

    let x_min = xs[0];
    let x_max = xs[n - 1];
    let mut out = Vec::with_capacity(num_samples);
    let mut seg = 0usize;
    for step in 0..num_samples {
        let t_global = step as f64 / (num_samples - 1) as f64;
        let x = if step + 1 == num_samples {
            x_max
        } else {
            x_min + (x_max - x_min) * t_global
        };
        while seg + 2 < n && x > xs[seg + 1] {
            seg += 1;
        }
        let dx = h[seg];
        let s = ((x - xs[seg]) / dx).clamp(0.0, 1.0);
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        let y = h00 * ys[seg] + h10 * dx * d[seg] + h01 * ys[seg + 1] + h11 * dx * d[seg + 1];
        out.push([x, y]);
    }
    out
}

fn infer_x_axis_label(
    x_is_numeric: bool,
    unit: &str,
    prefix: &str,
    corner: &str,
    orientation: &str,
    lang: &str,
) -> String {
    let tr = !lang.eq_ignore_ascii_case("EN");
    if x_is_numeric {
        let u_low = unit.to_lowercase();
        if matches!(u_low.as_str(), "k" | "°c" | "℃" | "°f" | "degc") {
            let base = if tr { "Sıcaklık" } else { "Temperature" };
            return format!("{base} [{unit}]");
        }
        if matches!(u_low.as_str(), "mpa" | "gpa" | "kpa" | "pa" | "bar") {
            let base = if tr {
                "Gerilme / Basınç"
            } else {
                "Stress / Pressure"
            };
            return format!("{base} [{unit}]");
        }
        if matches!(
            u_low.as_str(),
            "s" | "ms" | "us" | "µs" | "ns" | "ps" | "min" | "h"
        ) {
            let base = if tr { "Zaman" } else { "Time" };
            return format!("{base} [{unit}]");
        }
        if matches!(u_low.as_str(), "mm" | "cm" | "m" | "um" | "µm" | "nm") {
            let base = if tr {
                "Mesafe / Boyut"
            } else {
                "Distance / Size"
            };
            return format!("{base} [{unit}]");
        }
        if u_low == "%" {
            return if !prefix.is_empty() {
                format!("{prefix} [%]")
            } else if tr {
                "Oran [%]".to_string()
            } else {
                "Ratio [%]".to_string()
            };
        }
        if !prefix.is_empty() && !unit.is_empty() {
            let clean_p = prefix.trim_end_matches('=').trim();
            return format!("{clean_p} [{unit}]");
        }
        if !prefix.is_empty() {
            return prefix.trim_end_matches('=').trim().to_string();
        }
        if !unit.is_empty() {
            let base = if tr { "Koşul" } else { "Condition" };
            return format!("{base} [{unit}]");
        }
        return if tr {
            "X Değeri".to_string()
        } else {
            "X Value".to_string()
        };
    }

    if orientation == "cols_as_series" && !corner.is_empty() {
        return corner.to_string();
    }
    if tr {
        if orientation == "cols_as_series" {
            "Malzeme / Seri".to_string()
        } else {
            "Koşul / Parametre".to_string()
        }
    } else if orientation == "cols_as_series" {
        "Material / Series".to_string()
    } else {
        "Condition / Parameter".to_string()
    }
}

fn infer_y_axis_label(banner: &str, normalization: &str, lang: &str) -> String {
    let tr = !lang.eq_ignore_ascii_case("EN");
    let base = if !banner.is_empty() {
        banner.to_string()
    } else if tr {
        "Değer".to_string()
    } else {
        "Value".to_string()
    };
    match normalization {
        "row_max_pct" => {
            if tr {
                format!("{base} (Maks %)")
            } else {
                format!("{base} (% of Max)")
            }
        }
        "first_pct" => {
            if tr {
                format!("{base} (İlk %)")
            } else {
                format!("{base} (% of First)")
            }
        }
        "total_share_pct" => {
            if tr {
                format!("{base} (Pay %)")
            } else {
                format!("{base} (Share %)")
            }
        }
        _ => base,
    }
}

fn empty_response(message: &str) -> AnalyzeResponse {
    AnalyzeResponse {
        excluded_total_rows: 0,
        excluded_total_columns: 0,
        ok: true,
        empty: true,
        message: message.to_string(),
        blocks: Vec::new(),
        active_block: None,
        banner: String::new(),
        corner: String::new(),
        x_is_numeric: false,
        x_unit: String::new(),
        x_prefix: String::new(),
        suggested_title: String::new(),
        suggested_x_label: String::new(),
        suggested_y_label: String::new(),
        x_categories: Vec::new(),
        x_positions: Vec::new(),
        series: Vec::new(),
        series_definitions: Vec::new(),
        heatmap: HeatmapOutput {
            row_labels: Vec::new(),
            col_labels: Vec::new(),
            cells: Vec::new(),
            raw_cells: Vec::new(),
            min: 0.0,
            max: 1.0,
        },
        kpi: KpiOutput {
            total_series: 0,
            active_series: 0,
            point_count: 0,
            min: None,
            max: None,
            mean: None,
            min_positive: None,
            non_positive_count: 0,
        },
    }
}

fn analyze_matrix(req: AnalyzeRequest) -> AnalyzeResponse {
    if req.manual_series.is_some() {
        return analyze_manual_series(req);
    }
    let tr = !req.lang.eq_ignore_ascii_case("EN");
    let mut range_cells = Vec::new();
    let mut range_offset = (0, 0);
    if let Some([top, left, bottom, right]) = req.selected_range {
        if top > bottom
            || left > right
            || bottom >= req.cells.len()
            || req.cells[top..=bottom].iter().any(|row| right >= row.len())
        {
            return empty_response(if tr {
                "Geçersiz hücre aralığı."
            } else {
                "Invalid cell range."
            });
        }
        range_cells = req.cells[top..=bottom]
            .iter()
            .map(|row| row[left..=right].to_vec())
            .collect();
        range_offset = (top, left);
    }
    let mut raw_blocks = split_blocks(if req.selected_range.is_some() {
        &range_cells
    } else {
        &req.cells
    });
    for block in &mut raw_blocks {
        block.row_offset += range_offset.0;
        block.col_offset += range_offset.1;
    }
    if raw_blocks.is_empty() {
        let msg = if tr {
            "Tabloda çizilecek en az 2×2 boyutunda veri bloğu bulunamadı."
        } else {
            "No valid 2×2 matrix block found in table."
        };
        return empty_response(msg);
    }

    let mut block_summaries = Vec::with_capacity(raw_blocks.len());
    for (idx, blk) in raw_blocks.iter().enumerate() {
        let hdr = detect_headers(&blk.grid, &req.header_mode);
        let title = match (!hdr.banner_text.is_empty(), !hdr.corner_text.is_empty()) {
            (true, true) => format!("{} · {}", hdr.banner_text, hdr.corner_text),
            (true, false) => hdr.banner_text.clone(),
            (false, true) => hdr.corner_text.clone(),
            (false, false) => {
                if tr {
                    format!("Tablo Bloğu {}", idx + 1)
                } else {
                    format!("Table Block {}", idx + 1)
                }
            }
        };
        block_summaries.push(BlockSummary {
            index: idx,
            label: title,
            row_start: blk.row_offset,
            row_end: blk.row_offset + blk.grid.len() - 1,
            col_start: blk.col_offset,
            col_end: blk.col_offset + blk.grid[0].len() - 1,
        });
    }

    let selected_idx = req.block_index.min(raw_blocks.len() - 1);
    let blk = &raw_blocks[selected_idx];
    let hdr = detect_headers(&blk.grid, &req.header_mode);
    let rows = blk.grid.len();
    let cols = blk.grid[0].len();
    if hdr.data_start_row >= rows || cols < 2 {
        let msg = if tr {
            "Seçili başlık modunda veri satırı kalmadı."
        } else {
            "No data rows remain under the selected header mode."
        };
        let mut resp = empty_response(msg);
        resp.blocks = block_summaries;
        return resp;
    }

    let mut col_labels: Vec<String> = if let Some(hr) = hdr.header_row {
        (1..cols)
            .map(|c| {
                let text = clean_header_cell(&blk.grid[hr][c]);
                if text.is_empty() {
                    format!("C{c}")
                } else {
                    text
                }
            })
            .collect()
    } else {
        (1..cols).map(|c| format!("C{c}")).collect()
    };

    let keep_columns: Vec<usize> = col_labels
        .iter()
        .enumerate()
        .filter(|(_, label)| !req.exclude_totals || !is_pivot_total(label))
        .map(|(index, _)| index)
        .collect();
    let excluded_total_columns = col_labels.len() - keep_columns.len();
    col_labels = keep_columns
        .iter()
        .map(|&index| col_labels[index].clone())
        .collect();
    let mut excluded_total_rows = 0;
    let mut row_labels: Vec<String> = Vec::new();
    let mut source_rows = Vec::new();
    let mut body_matrix: Vec<Vec<Option<f64>>> = Vec::new();
    for r in hdr.data_start_row..rows {
        let row_slice = &blk.grid[r];
        let parsed_vals: Vec<Option<f64>> = keep_columns
            .iter()
            .map(|&c| parse_pure_number(&row_slice[c + 1]))
            .collect();
        let label_raw = clean_header_cell(&row_slice[0]);
        if req.exclude_totals && is_pivot_total(&label_raw) {
            excluded_total_rows += 1;
            continue;
        }
        if label_raw.is_empty() && parsed_vals.iter().all(Option::is_none) {
            continue;
        }
        let row_label = if label_raw.is_empty() {
            format!("R{}", row_labels.len() + 1)
        } else {
            label_raw
        };
        row_labels.push(row_label);
        source_rows.push(blk.row_offset + r);
        body_matrix.push(parsed_vals);
    }

    if row_labels.is_empty() || col_labels.is_empty() {
        let msg = if tr {
            "Sayısal matris hücresi bulunamadı."
        } else {
            "No numeric matrix values found."
        };
        let mut resp = empty_response(msg);
        resp.blocks = block_summaries;
        return resp;
    }

    let (x_categories, series_names, oriented_raw): (
        Vec<String>,
        Vec<String>,
        Vec<Vec<Option<f64>>>,
    ) = if req.orientation == "cols_as_series" {
        let mut transposed = vec![vec![None; row_labels.len()]; col_labels.len()];
        for (r_idx, row_vals) in body_matrix.iter().enumerate() {
            for (c_idx, &val) in row_vals.iter().enumerate() {
                transposed[c_idx][r_idx] = val;
            }
        }
        (row_labels.clone(), col_labels.clone(), transposed)
    } else {
        (col_labels.clone(), row_labels.clone(), body_matrix.clone())
    };

    // Disambiguate duplicate series names so selection toggles remain 1-to-1
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut unique_series_names = Vec::with_capacity(series_names.len());
    for name in series_names {
        if seen_names.insert(name.clone()) {
            unique_series_names.push(name);
        } else {
            let mut suffix = 2usize;
            loop {
                let candidate = format!("{name} ({suffix})");
                if seen_names.insert(candidate.clone()) {
                    unique_series_names.push(candidate);
                    break;
                }
                suffix += 1;
            }
        }
    }

    // Parse X quantities
    let parsed_quantities: Vec<Option<ParsedHeaderQuantity>> = x_categories
        .iter()
        .map(|lbl| parse_header_quantity(lbl))
        .collect();

    let (x_is_numeric, x_unit, x_prefix, x_positions) = match req.x_mode.as_str() {
        "categorical" => {
            let pos = (0..x_categories.len()).map(|i| i as f64).collect();
            (false, String::new(), String::new(), pos)
        }
        "numeric" => {
            if parsed_quantities.iter().all(Option::is_some) {
                let qs: Vec<&ParsedHeaderQuantity> = parsed_quantities
                    .iter()
                    .map(|q| q.as_ref().unwrap())
                    .collect();
                let unit = qs
                    .iter()
                    .find(|q| !q.unit.is_empty())
                    .map(|q| q.unit.clone())
                    .unwrap_or_default();
                let prefix = qs
                    .iter()
                    .find(|q| !q.prefix.is_empty())
                    .map(|q| q.prefix.clone())
                    .unwrap_or_default();
                let pos: Vec<f64> = qs.iter().map(|q| q.value).collect();
                (true, unit, prefix, pos)
            } else {
                // Partial numeric fallback: use parsed value when present, else index
                let pos: Vec<f64> = parsed_quantities
                    .iter()
                    .enumerate()
                    .map(|(i, q)| q.as_ref().map(|p| p.value).unwrap_or(i as f64))
                    .collect();
                let unit = parsed_quantities
                    .iter()
                    .flatten()
                    .find(|q| !q.unit.is_empty())
                    .map(|q| q.unit.clone())
                    .unwrap_or_default();
                (true, unit, String::new(), pos)
            }
        }
        _ => {
            // "auto": use numeric X only when every X label parses cleanly,
            // is not an attached material code like "P20" / "AA7075",
            // shares a consistent unit/prefix, and has distinct X values.
            if x_categories.len() >= 2 && parsed_quantities.iter().all(Option::is_some) {
                let qs: Vec<&ParsedHeaderQuantity> = parsed_quantities
                    .iter()
                    .map(|q| q.as_ref().unwrap())
                    .collect();
                let any_attached_code = qs
                    .iter()
                    .any(|q| q.attached_alpha_prefix && q.unit.is_empty());
                let first_unit = qs[0].unit.to_lowercase();
                let first_prefix = qs[0].prefix.to_lowercase();
                let same_signature = qs.iter().all(|q| {
                    q.unit.to_lowercase() == first_unit && q.prefix.to_lowercase() == first_prefix
                });
                let mut distinct_vals = true;
                for i in 0..qs.len() {
                    for j in (i + 1)..qs.len() {
                        if (qs[i].value - qs[j].value).abs() < 1e-12 {
                            distinct_vals = false;
                        }
                    }
                }
                if !any_attached_code && same_signature && distinct_vals {
                    let pos: Vec<f64> = qs.iter().map(|q| q.value).collect();
                    (true, qs[0].unit.clone(), qs[0].prefix.clone(), pos)
                } else {
                    let pos = (0..x_categories.len()).map(|i| i as f64).collect();
                    (false, String::new(), String::new(), pos)
                }
            } else {
                let pos = (0..x_categories.len()).map(|i| i as f64).collect();
                (false, String::new(), String::new(), pos)
            }
        }
    };

    let disabled_set: HashSet<String> = req.disabled_series.into_iter().collect();

    // Normalize values per series and build series outputs + heatmap cells
    let mut series_outputs = Vec::with_capacity(unique_series_names.len());
    let mut norm_matrix: Vec<Vec<Option<f64>>> =
        vec![vec![None; x_categories.len()]; unique_series_names.len()];

    let mut active_values: Vec<f64> = Vec::new();
    let mut non_positive_count = 0usize;
    let mut min_positive: Option<f64> = None;

    for (s_idx, s_name) in unique_series_names.iter().enumerate() {
        let enabled = !disabled_set.contains(s_name);
        let raw_row = &oriented_raw[s_idx];
        let finite_raw: Vec<f64> = raw_row.iter().copied().flatten().collect();
        let raw_max = finite_raw.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let raw_first = finite_raw.first().copied().unwrap_or(0.0);
        let raw_abs_sum: f64 = finite_raw.iter().map(|v| v.abs()).sum();
        let raw_sum: f64 = finite_raw.iter().sum();

        let mut pts: Vec<PlotPoint> = Vec::new();
        for (c_idx, maybe_raw) in raw_row.iter().enumerate() {
            if let Some(rv) = *maybe_raw {
                let y = match req.normalization.as_str() {
                    "row_max_pct" => {
                        if raw_max.abs() > 1e-15 {
                            (rv / raw_max) * 100.0
                        } else {
                            0.0
                        }
                    }
                    "first_pct" => {
                        if raw_first.abs() > 1e-15 {
                            (rv / raw_first) * 100.0
                        } else {
                            0.0
                        }
                    }
                    "total_share_pct" => {
                        if raw_abs_sum > 1e-15 {
                            (rv / raw_abs_sum) * 100.0
                        } else {
                            0.0
                        }
                    }
                    _ => rv,
                };
                norm_matrix[s_idx][c_idx] = Some(y);
                let share_pct = if raw_abs_sum > 1e-15 {
                    (rv.abs() / raw_abs_sum) * 100.0
                } else {
                    0.0
                };
                pts.push(PlotPoint {
                    x: x_positions[c_idx],
                    y,
                    raw_y: rv,
                    x_label: x_categories[c_idx].clone(),
                    col_index: c_idx,
                    replicate_index: None,
                    share_pct,
                });
            }
        }

        if x_is_numeric {
            pts.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
        }

        let xs_vec: Vec<f64> = pts.iter().map(|p| p.x).collect();
        let ys_vec: Vec<f64> = pts.iter().map(|p| p.y).collect();
        let smooth_points = monotone_pchip_curve(&xs_vec, &ys_vec, req.smooth_samples.max(16));

        let min_y = ys_vec.iter().copied().reduce(f64::min);
        let max_y = ys_vec.iter().copied().reduce(f64::max);

        if enabled {
            for &y in &ys_vec {
                active_values.push(y);
                if y <= 0.0 {
                    non_positive_count += 1;
                } else {
                    min_positive = Some(min_positive.map_or(y, |cur| cur.min(y)));
                }
            }
        }

        series_outputs.push(SeriesOutput {
            name: s_name.clone(),
            enabled,
            points: pts,
            smooth_points,
            min_y,
            max_y,
            sum_y: raw_sum,
        });
    }

    let kpi_min = active_values.iter().copied().reduce(f64::min);
    let kpi_max = active_values.iter().copied().reduce(f64::max);
    let kpi_mean = if active_values.is_empty() {
        None
    } else {
        Some(active_values.iter().sum::<f64>() / active_values.len() as f64)
    };
    let total_series_count = series_outputs.len();
    let active_series_count = series_outputs.iter().filter(|s| s.enabled).count();

    // Heatmap reflects active series rows × X columns
    let mut hm_row_labels = Vec::new();
    let mut hm_cells = Vec::new();
    let mut hm_raw_cells = Vec::new();
    for (s_idx, s_out) in series_outputs.iter().enumerate() {
        if s_out.enabled {
            hm_row_labels.push(s_out.name.clone());
            hm_cells.push(norm_matrix[s_idx].clone());
            hm_raw_cells.push(oriented_raw[s_idx].clone());
        }
    }
    let hm_min = kpi_min.unwrap_or(0.0);
    let hm_max = kpi_max.unwrap_or(1.0);

    let suggested_title = match (!hdr.banner_text.is_empty(), !hdr.corner_text.is_empty()) {
        (true, true) => format!("{} · {}", hdr.banner_text, hdr.corner_text),
        (true, false) => hdr.banner_text.clone(),
        (false, true) => hdr.corner_text.clone(),
        (false, false) => String::new(),
    };
    let suggested_x_label = infer_x_axis_label(
        x_is_numeric,
        &x_unit,
        &x_prefix,
        &hdr.corner_text,
        &req.orientation,
        &req.lang,
    );
    let suggested_y_label = infer_y_axis_label(&hdr.banner_text, &req.normalization, &req.lang);

    let active_block = ActiveBlockLayout {
        index: selected_idx,
        row_offset: blk.row_offset,
        col_offset: blk.col_offset,
        height: rows,
        width: cols,
        banner_row: hdr.banner_row.map(|r| blk.row_offset + r),
        header_row: hdr.header_row.map(|r| blk.row_offset + r),
        data_start_row: blk.row_offset + hdr.data_start_row,
        label_col: blk.col_offset,
    };

    // Keep automatic series attached to their original row/column. This also
    // preserves sparse cells, filtered totals, synthesized labels and X policy
    // when explicit series are subsequently added to the same chart.
    let series_definitions = series_outputs.iter().enumerate().map(|(index, series)| {
        let columns = req.orientation == "cols_as_series";
        let source_index = if columns { blk.col_offset + keep_columns[index] + 1 } else { source_rows[index] };
        let contiguous_columns = keep_columns.windows(2).all(|pair| pair[1] == pair[0] + 1);
        let contiguous_rows = source_rows.windows(2).all(|pair| pair[1] == pair[0] + 1);
        let (x_range, y_range) = if columns && contiguous_rows {
            (Some([source_rows[0], blk.col_offset, *source_rows.last().unwrap(), blk.col_offset]),
             Some([source_rows[0], source_index, *source_rows.last().unwrap(), source_index]))
        } else if !columns && contiguous_columns {
            let left = blk.col_offset + keep_columns[0] + 1;
            let right = blk.col_offset + keep_columns.last().unwrap() + 1;
            (hdr.header_row.map(|row| [blk.row_offset + row, left, blk.row_offset + row, right]),
             Some([source_index, left, source_index, right]))
        } else { (None, None) };
        serde_json::json!({"name": series.name, "x_source": "series", "x_range": x_range, "y_range": y_range,
            "pivot": PivotSeries { selected_range: req.selected_range, block_index: selected_idx,
                header_mode: req.header_mode.clone(), orientation: req.orientation.clone(),
                x_mode: req.x_mode.clone(), exclude_totals: req.exclude_totals, source_index }})
    }).collect();

    AnalyzeResponse {
        excluded_total_rows,
        excluded_total_columns,
        ok: true,
        empty: false,
        message: String::new(),
        blocks: block_summaries,
        active_block: Some(active_block),
        banner: hdr.banner_text,
        corner: hdr.corner_text,
        x_is_numeric,
        x_unit,
        x_prefix,
        suggested_title,
        suggested_x_label,
        suggested_y_label,
        x_categories,
        x_positions,
        series: series_outputs,
        series_definitions,
        heatmap: HeatmapOutput {
            row_labels: hm_row_labels,
            col_labels: if req.orientation == "cols_as_series" {
                row_labels
            } else {
                col_labels
            },
            cells: hm_cells,
            raw_cells: hm_raw_cells,
            min: hm_min,
            max: hm_max,
        },
        kpi: KpiOutput {
            total_series: total_series_count,
            active_series: active_series_count,
            point_count: active_values.len(),
            min: kpi_min,
            max: kpi_max,
            mean: kpi_mean,
            min_positive,
            non_positive_count,
        },
    }
}

fn parse_delimited_lines(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.trim().is_empty() {
            field.clear();
            in_quotes = true;
        } else if ch == delimiter {
            current_row.push(field.trim().to_string());
            field.clear();
        } else if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            current_row.push(field.trim().to_string());
            field.clear();
            rows.push(current_row);
            current_row = Vec::new();
        } else if ch == '\n' {
            current_row.push(field.trim().to_string());
            field.clear();
            rows.push(current_row);
            current_row = Vec::new();
        } else {
            field.push(ch);
        }
    }

    if !field.is_empty() || !current_row.is_empty() {
        current_row.push(field.trim().to_string());
        rows.push(current_row);
    }

    while rows
        .last()
        .map(|r| r.iter().all(|c| c.trim().is_empty()))
        .unwrap_or(false)
    {
        rows.pop();
    }
    rows
}

pub fn parse_clipboard_text(text: &str) -> Vec<Vec<String>> {
    let trimmed = text.trim_matches(|c| c == '\u{feff}');
    if trimmed.trim().is_empty() {
        return Vec::new();
    }
    let non_empty_lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    if non_empty_lines.is_empty() {
        return Vec::new();
    }

    if non_empty_lines.iter().any(|l| l.contains('\t')) {
        return parse_delimited_lines(trimmed, '\t');
    }

    let semi_lines = non_empty_lines.iter().filter(|l| l.contains(';')).count();
    if semi_lines * 2 >= non_empty_lines.len() && semi_lines >= 1 {
        return parse_delimited_lines(trimmed, ';');
    }

    let comma_counts: Vec<usize> = non_empty_lines
        .iter()
        .map(|l| l.chars().filter(|&c| c == ',').count())
        .collect();
    if comma_counts.iter().filter(|&&c| c >= 1).count() * 2 >= non_empty_lines.len() {
        return parse_delimited_lines(trimmed, ',');
    }

    // Whitespace-aligned table fallback (e.g. copied from PDF / terminal / LaTeX)
    let mut rows: Vec<Vec<String>> = Vec::new();
    for raw_line in trimmed.lines() {
        if raw_line.trim().is_empty() {
            rows.push(Vec::new());
        } else {
            let tokens: Vec<String> = raw_line.split_whitespace().map(|t| t.to_string()).collect();
            rows.push(tokens);
        }
    }
    while rows.last().map(|r| r.is_empty()).unwrap_or(false) {
        rows.pop();
    }
    rows
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot.rs:1703-1720
// Source file SHA-256: c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2
pub fn carbon_plot_analyze_json(request_json: &str) -> crate::Result<String> {
    let req: AnalyzeRequest = serde_json::from_str(request_json)
        .map_err(|err| crate::Error::Analysis(format!("Invalid CarbonPlot request JSON: {err}")))?;
    let response = analyze_matrix(req);
    serde_json::to_string(&response).map_err(|err| crate::Error::Analysis(err.to_string()))
}

pub(crate) fn analyze_matrix_value(request: serde_json::Value) -> crate::Result<serde_json::Value> {
    let request = serde_json::from_value(request)
        .map_err(|error| crate::Error::Analysis(format!("Invalid CarbonPlot request JSON: {error}")))?;
    serde_json::to_value(analyze_matrix(request))
        .map_err(|error| crate::Error::Analysis(error.to_string()))
}

pub fn analyze_host_matrix(
    options: serde_json::Value,
    cells: Vec<Vec<String>>,
    sheet_cells: HashMap<String, Vec<Vec<String>>>,
) -> crate::Result<serde_json::Value> {
    let mut request: AnalyzeRequest = serde_json::from_value(options)
        .map_err(|err| crate::Error::Analysis(format!("Invalid CarbonPlot request JSON: {err}")))?;
    request.cells = cells;
    request.sheet_cells = sheet_cells;
    if !matches!(
        request.header_mode.as_str(),
        "auto" | "banner_and_header" | "single_header" | "none"
    ) {
        request.header_mode = default_auto();
    }
    if !matches!(
        request.orientation.as_str(),
        "rows_as_series" | "cols_as_series"
    ) {
        request.orientation = default_orientation();
    }
    if !matches!(request.x_mode.as_str(), "auto" | "numeric" | "categorical") {
        request.x_mode = default_auto();
    }
    if !matches!(
        request.normalization.as_str(),
        "raw" | "row_max_pct" | "first_pct" | "total_share_pct"
    ) {
        request.normalization = default_raw();
    }
    request.smooth_samples = request.smooth_samples.max(16);
    request.lang = if request.lang.eq_ignore_ascii_case("EN") {
        "EN"
    } else {
        "TR"
    }
    .into();
    serde_json::to_value(analyze_matrix(request))
        .map_err(|err| crate::Error::Analysis(err.to_string()))
}

pub fn carbon_plot_parse_text_json(text: &str) -> crate::Result<String> {
    let cells = parse_clipboard_text(text);
    let payload = serde_json::json!({
        "ok": true,
        "cells": cells,
    });
    serde_json::to_string(&payload).map_err(|err| crate::Error::Analysis(err.to_string()))
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot.rs:1721-1923
// Source file SHA-256: c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2
#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dislocation_cells() -> Vec<Vec<String>> {
        vec![
            vec!["Dislocation".into(), "".into(), "".into(), "".into()],
            vec!["Step0".into(), "300K".into(), "600K".into(), "900K".into()],
            vec!["P20".into(), "524".into(), "8".into(), "0".into()],
            vec!["P40".into(), "327".into(), "9".into(), "0".into()],
            vec!["P80".into(), "149".into(), "0".into(), "0".into()],
            vec!["P120".into(), "52".into(), "0".into(), "0".into()],
            vec!["Single".into(), "2649".into(), "163".into(), "0".into()],
        ]
    }

    #[test]
    fn analyzes_dislocation_temperature_matrix_and_preserves_monotone_pchip() {
        let req = AnalyzeRequest {
            manual_series: None,
            sheet_cells: HashMap::new(),
            cells: sample_dislocation_cells(),
            selected_range: None,
            exclude_totals: true,
            block_index: 0,
            header_mode: "auto".into(),
            orientation: "rows_as_series".into(),
            x_mode: "auto".into(),
            normalization: "raw".into(),
            disabled_series: Vec::new(),
            smooth_samples: 40,
            lang: "TR".into(),
        };
        let res = analyze_matrix(req);
        assert!(res.ok && !res.empty);
        assert_eq!(res.banner, "Dislocation");
        assert_eq!(res.corner, "Step0");
        assert!(res.x_is_numeric);
        assert_eq!(res.x_unit, "K");
        assert_eq!(res.x_positions, vec![300.0, 600.0, 900.0]);
        assert_eq!(res.suggested_x_label, "Sıcaklık [K]");
        assert_eq!(res.suggested_y_label, "Dislocation");
        assert_eq!(res.series.len(), 5);
        assert_eq!(res.series[0].name, "P20");
        assert_eq!(res.series[4].name, "Single");
        assert_eq!(res.kpi.max, Some(2649.0));
        assert_eq!(res.kpi.min, Some(0.0));
        assert_eq!(res.kpi.min_positive, Some(8.0));

        // Monotone PCHIP must never dip below 0 for [524, 8, 0]
        for [_, y] in &res.series[0].smooth_points {
            assert!(*y >= -1e-12, "PCHIP overshot below 0: {y}");
            assert!(*y <= 524.0 + 1e-9);
        }
    }

    #[test]
    fn handles_pandas_unnamed_merged_banner_and_transposed_categorical_mode() {
        let mut cells = sample_dislocation_cells();
        cells[0] = vec![
            "Dislocation".into(),
            "Unnamed: 1".into(),
            "Unnamed: 2".into(),
            "Unnamed: 3".into(),
        ];
        let req = AnalyzeRequest {
            manual_series: None,
            sheet_cells: HashMap::new(),
            cells,
            selected_range: None,
            exclude_totals: true,
            block_index: 0,
            header_mode: "auto".into(),
            orientation: "cols_as_series".into(),
            x_mode: "auto".into(),
            normalization: "row_max_pct".into(),
            disabled_series: vec!["900K".into()],
            smooth_samples: 32,
            lang: "EN".into(),
        };
        let res = analyze_matrix(req);
        assert!(!res.empty);
        assert_eq!(res.banner, "Dislocation");
        assert!(!res.x_is_numeric);
        assert_eq!(
            res.x_categories,
            vec!["P20", "P40", "P80", "P120", "Single"]
        );
        assert_eq!(res.series.len(), 3);
        assert_eq!(res.kpi.active_series, 2);
        assert_eq!(res.series[0].name, "300K");
        assert!((res.series[0].max_y.unwrap() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn parses_arbitrary_units_and_clipboard_tsv() {
        let tsv = "Hardness\t\t\t\nAlloy\t-40 °C\t25 °C\t150 °C\nAZ31\t82,5\t74,0\t58,2\nWE43\t96,0\t91,5\t84,0\n";
        let cells = parse_clipboard_text(tsv);
        let req = AnalyzeRequest {
            manual_series: None,
            sheet_cells: HashMap::new(),
            cells,
            selected_range: None,
            exclude_totals: true,
            block_index: 0,
            header_mode: "auto".into(),
            orientation: "rows_as_series".into(),
            x_mode: "auto".into(),
            normalization: "raw".into(),
            disabled_series: Vec::new(),
            smooth_samples: 32,
            lang: "EN".into(),
        };
        let res = analyze_matrix(req);
        assert!(res.x_is_numeric);
        assert_eq!(res.x_unit, "°C");
        assert_eq!(res.x_positions, vec![-40.0, 25.0, 150.0]);
        assert_eq!(res.suggested_x_label, "Temperature [°C]");
        assert!((res.series[0].points[0].y - 82.5).abs() < 1e-9);
    }
    #[test]
    fn pivot_totals_and_range_preserve_source_coordinates() {
        let cells = vec![
            vec!["outside", "", "", "", ""],
            vec!["", "Material", "Cold", "Hot", "Grand Total"],
            vec!["", "Total alloy", "2", "3", "5"],
            vec!["", "B", "4", "5", "9"],
            vec!["", "Genel Toplam", "6", "8", "14"],
        ];
        for orientation in ["rows_as_series", "cols_as_series"] {
            for exclude in [true, false] {
                let req: AnalyzeRequest = serde_json::from_value(serde_json::json!({
                    "cells": cells, "selected_range": [1, 1, 4, 4],
                    "orientation": orientation, "exclude_totals": exclude,
                    "header_mode": "single_header"
                }))
                .unwrap();
                let result = analyze_matrix(req);
                assert!(!result.empty);
                assert_eq!(result.kpi.point_count, if exclude { 4 } else { 9 });
                assert_eq!(result.excluded_total_rows, usize::from(exclude));
                assert_eq!(result.excluded_total_columns, usize::from(exclude));
                let block = result.active_block.unwrap();
                assert_eq!((block.row_offset, block.col_offset), (1, 1));
                assert_eq!(block.header_row, Some(1));
            }
        }
        let bad: AnalyzeRequest = serde_json::from_value(serde_json::json!({
            "cells": [["A", "B"]], "selected_range": [0, 0, 99, 99]
        }))
        .unwrap();
        assert!(analyze_matrix(bad).empty);
    }
    #[test]
    fn manual_series_bind_across_sheets_by_identity() {
        let req = serde_json::from_value(serde_json::json!({
            "cells": [["999"]],
            "sheet_cells": {"x": [["1"], ["2"]], "y": [["10", "20"], ["11", "21"]]},
            "manual_series": [
                {"name": "A", "x_sheet": "x", "y_sheet": "y", "x_range": [0,0,1,0], "y_range": [0,0,1,0]},
                {"name": "B", "x_sheet": "x", "y_sheet": "y", "x_range": [0,0,1,0], "y_range": [0,1,1,1]}
            ]
        })).unwrap();
        let result = analyze_matrix(req);
        assert!(result.ok);
        assert_eq!(result.kpi.point_count, 4);
        assert_eq!(result.series[1].points[1].raw_y, 21.0);
        let invalid = serde_json::from_value(serde_json::json!({
            "cells": [["1", "2"]],
            "manual_series": [{"name": "A", "x_sheet": "missing", "x_range": [0,0,0,0], "y_range": [0,1,0,1]}]
        })).unwrap();
        assert!(!analyze_matrix(invalid).ok);
    }
    #[test]
    fn manual_series_support_pivot_categories_quantities_and_repeated_numeric_x() {
        for (labels, numeric) in [
            (vec!["Cold", "Hot"], false),
            (vec!["300K", "600K"], true),
            (vec!["1", "1"], true),
        ] {
            let request = serde_json::from_value(serde_json::json!({
                "cells": [labels, ["10", "20"]],
                "manual_series": [{"name":"A", "x_range":[0,0,0,1],"y_range":[1,0,1,1]}]
            }))
            .unwrap();
            let response = analyze_matrix(request);
            assert!(response.ok);
            assert_eq!(response.x_is_numeric, numeric);
            assert_eq!(response.kpi.point_count, 2);
        }
        let request = serde_json::from_value(serde_json::json!({
            "cells": [["Cold","Hot"],["10","20"],["Hot","Cold"],["30","40"]],
            "manual_series": [
                {"name":"A","x_range":[0,0,0,1],"y_range":[1,0,1,1]},
                {"name":"B","x_range":[2,0,2,1],"y_range":[3,0,3,1]}
            ]
        }))
        .unwrap();
        let response = analyze_matrix(request);
        assert_eq!(response.series[1].points[0].x_label, "Cold");
        assert_eq!(response.series[1].points[0].y, 40.0);
    }
}
