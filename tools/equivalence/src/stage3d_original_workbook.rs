#![allow(dead_code)]
type Result<T> = std::result::Result<T, String>;
fn message(s: impl ToString) -> String {
    s.to_string()
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:1-431
// Source file SHA-256: 5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    id: String,
    name: String,
    cells: Vec<Vec<String>>,
    rows: usize,
    columns: usize,
    #[serde(default)]
    column_widths: BTreeMap<usize, i32>,
    #[serde(default)]
    row_heights: BTreeMap<usize, i32>,
    #[serde(default)]
    datasheet_state: Option<serde_json::Value>,
    #[serde(skip)]
    undo: Vec<SheetContent>,
    #[serde(skip)]
    redo: Vec<SheetContent>,
}

#[derive(Clone)]
struct SheetContent {
    cells: Vec<Vec<String>>,
    datasheet_state: Option<serde_json::Value>,
}

impl Sheet {
    fn content(&self) -> SheetContent {
        SheetContent {
            cells: self.cells.clone(),
            datasheet_state: self.datasheet_state.clone(),
        }
    }

    fn record_edit(&mut self) {
        self.undo.push(self.content());
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    sheets: Vec<Sheet>,
    active: String,
    next_id: usize,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Action {
    Add {
        name: String,
        #[serde(default)]
        cells: Vec<Vec<String>>,
    },
    Select {
        id: String,
    },
    Rename {
        name: String,
        #[serde(default)]
        id: Option<String>,
    },
    Replace {
        cells: Vec<Vec<String>>,
    },
    Spreadsheet {
        id: String,
        cells: Vec<Vec<String>>,
        state: serde_json::Value,
        rows: usize,
        columns: usize,
        #[serde(default)]
        column_widths: Vec<(usize, i32)>,
        #[serde(default)]
        row_heights: Vec<(usize, i32)>,
    },
    Remove {
        id: String,
    },
    Grow {
        rows: usize,
        columns: usize,
    },
    Dimensions {
        columns: Vec<(usize, i32)>,
        rows: Vec<(usize, i32)>,
        row_count: usize,
    },
    Undo,
    Redo,
}

fn trim_cells(mut cells: Vec<Vec<String>>) -> Vec<Vec<String>> {
    for row in &mut cells {
        while row.last().is_some_and(|value| value.is_empty()) {
            row.pop();
        }
    }
    while cells.last().is_some_and(|row| row.is_empty()) {
        cells.pop();
    }
    cells
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 31
        && !name.chars().any(|c| "[]:*?/\\".contains(c))
}

impl Document {
    fn active_mut(&mut self) -> std::result::Result<&mut Sheet, String> {
        self.sheets
            .iter_mut()
            .find(|sheet| sheet.id == self.active)
            .ok_or_else(|| "No active worksheet.".into())
    }
    fn apply(&mut self, action: Action) -> std::result::Result<(), String> {
        match action {
            Action::Add { name, cells } => {
                let cleaned: String = name
                    .chars()
                    .filter(|&c| !"[]:*?/\\".contains(c))
                    .take(25)
                    .collect();
                let base = if cleaned.trim().is_empty() {
                    "Sheet"
                } else {
                    cleaned.trim()
                };
                let mut name = base.to_string();
                let mut suffix = 2;
                while self
                    .sheets
                    .iter()
                    .any(|sheet| sheet.name.eq_ignore_ascii_case(&name))
                {
                    name = format!("{base} ({suffix})");
                    suffix += 1;
                }
                self.next_id += 1;
                let id = format!("sheet{}", self.next_id);
                let cells = trim_cells(cells);
                let rows = 30.max(cells.len() + 5);
                let columns = 12.max(cells.iter().map(Vec::len).max().unwrap_or(0) + 2);
                self.sheets.push(Sheet {
                    id: id.clone(),
                    name,
                    cells,
                    rows,
                    columns,
                    ..Default::default()
                });
                self.active = id;
            }
            Action::Select { id } => {
                if !self.sheets.iter().any(|sheet| sheet.id == id) {
                    return Err("Worksheet no longer exists.".into());
                }
                self.active = id;
            }
            Action::Rename { name, id } => {
                let identity = id.as_deref().unwrap_or(&self.active);
                let index = self
                    .sheets
                    .iter()
                    .position(|sheet| sheet.id == identity)
                    .ok_or("Worksheet no longer exists.")?;
                let name = name.trim();
                if !valid_name(name)
                    || self
                        .sheets
                        .iter()
                        .any(|sheet| sheet.id != identity && sheet.name.eq_ignore_ascii_case(name))
                {
                    return Err(
                        "Use a unique sheet name (1–31 characters, without []:*?/\\).".into(),
                    );
                }
                self.sheets[index].name = name.to_string();
            }
            Action::Replace { cells } => {
                let cells = trim_cells(cells);
                let sheet = self.active_mut()?;
                if sheet.cells != cells {
                    sheet.record_edit();
                    sheet.cells = cells;
                    if sheet.cells.len() > sheet.rows {
                        sheet.rows = sheet.cells.len();
                        sheet.row_heights.clear();
                    }
                    sheet.columns = sheet
                        .columns
                        .max(sheet.cells.iter().map(Vec::len).max().unwrap_or(0));
                }
            }
            Action::Spreadsheet {
                id,
                cells,
                state,
                rows,
                columns,
                column_widths,
                row_heights,
            } => {
                let sheet = self
                    .sheets
                    .iter_mut()
                    .find(|sheet| sheet.id == id)
                    .ok_or("Worksheet no longer exists.")?;
                let cells = trim_cells(cells);
                if rows < cells.len()
                    || cells.iter().any(|row| row.len() > columns)
                    || rows > 1_000_000
                    || columns > 16_384
                {
                    return Err("Invalid spreadsheet dimensions.".into());
                }
                if sheet.cells != cells || sheet.datasheet_state.as_ref() != Some(&state) {
                    sheet.record_edit();
                    sheet.cells = cells;
                    sheet.datasheet_state = Some(state);
                    if sheet.rows != rows {
                        sheet.row_heights.clear();
                    }
                    sheet.rows = rows;
                    sheet.columns = columns;
                }
                sheet.column_widths = column_widths
                    .into_iter()
                    .filter(|(i, size)| *i < sheet.columns && (25..=2000).contains(size))
                    .collect();
                sheet.row_heights = row_heights
                    .into_iter()
                    .filter(|(i, size)| *i < sheet.rows && (15..=1000).contains(size))
                    .collect();
            }
            Action::Remove { id } => {
                if self.sheets.len() <= 1 {
                    return Err("Keep at least one worksheet.".into());
                }
                let index = self
                    .sheets
                    .iter()
                    .position(|sheet| sheet.id == id)
                    .ok_or("Worksheet no longer exists.")?;
                self.sheets.remove(index);
                if self.active == id {
                    self.active = self.sheets[index.min(self.sheets.len() - 1)].id.clone();
                }
            }
            Action::Grow { rows, columns } => {
                let sheet = self.active_mut()?;
                if rows > sheet.rows {
                    sheet.rows = rows;
                    sheet.row_heights.clear();
                }
                sheet.columns = sheet.columns.max(columns);
            }
            Action::Dimensions {
                columns,
                rows,
                row_count,
            } => {
                let sheet = self.active_mut()?;
                sheet.column_widths = columns
                    .into_iter()
                    .filter(|(i, size)| *i < sheet.columns && (25..=2000).contains(size))
                    .collect();
                if row_count == sheet.rows {
                    sheet.row_heights = rows
                        .into_iter()
                        .filter(|(i, size)| *i < sheet.rows && (15..=1000).contains(size))
                        .collect();
                }
            }
            Action::Undo | Action::Redo => {
                let undo = matches!(action, Action::Undo);
                let sheet = self.active_mut()?;
                let previous = if undo {
                    sheet.undo.pop()
                } else {
                    sheet.redo.pop()
                };
                if let Some(content) = previous {
                    let current = sheet.content();
                    if undo {
                        sheet.redo.push(current);
                    } else {
                        sheet.undo.push(current);
                    }
                    sheet.cells = content.cells;
                    sheet.datasheet_state = content.datasheet_state;
                }
            }
        }
        Ok(())
    }
}

pub struct WorkbookCore {
    document: Document,
}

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

impl WorkbookCore {
    pub fn sheet_tab_commands(&self, id: &str) -> Vec<(String, bool)> {
        if !self.document.sheets.iter().any(|s| s.id == id) {
            return vec![];
        }
        vec![
            ("rename".into(), true),
            ("close".into(), self.document.sheets.len() > 1),
        ]
    }
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:453-507
    // Source file SHA-256: 5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6
    pub fn range_highlights_json(&self, request_json: &str) -> Result<String> {
        let request =
            serde_json::from_str(request_json).map_err(|error| message(error.to_string()))?;
        serde_json::to_string(&self.document.range_markers(request))
            .map_err(|error| message(error.to_string()))
    }

    pub fn new() -> Self {
        Self {
            document: Document::default(),
        }
    }

    pub fn snapshot_json(&self) -> Result<String> {
        let active = self
            .document
            .sheets
            .iter()
            .find(|sheet| sheet.id == self.document.active);
        serde_json::to_string(&serde_json::json!({
            "document": self.document,
            "can_undo": active.is_some_and(|sheet| !sheet.undo.is_empty()),
            "can_redo": active.is_some_and(|sheet| !sheet.redo.is_empty()),
        }))
        .map_err(|error| message(error.to_string()))
    }

    pub fn apply_json(&mut self, action_json: &str) -> Result<String> {
        let action =
            serde_json::from_str(action_json).map_err(|error| message(error.to_string()))?;
        self.document.apply(action).map_err(message)?;
        self.snapshot_json()
    }

    pub fn restore_json(&mut self, document_json: &str) -> Result<String> {
        let document: Document =
            serde_json::from_str(document_json).map_err(|error| message(error.to_string()))?;
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        if document.sheets.is_empty()
            || !document.sheets.iter().any(|s| s.id == document.active)
            || document.sheets.iter().any(|s| {
                !ids.insert(&s.id)
                    || !names.insert(s.name.to_lowercase())
                    || !valid_name(&s.name)
                    || s.rows < s.cells.len()
                    || s.columns < s.cells.iter().map(Vec::len).max().unwrap_or(0)
            })
        {
            return Err(message("Invalid worksheet document."));
        }
        self.document = document;
        self.snapshot_json()
    }
}
