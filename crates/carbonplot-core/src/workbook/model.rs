// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:3-309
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
    Spreadsheet(SpreadsheetEdit),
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

#[derive(Deserialize)]
struct SpreadsheetEdit {
    id: String,
    cells: Vec<Vec<String>>,
    state: serde_json::Value,
    rows: usize,
    columns: usize,
    #[serde(default)]
    column_widths: Vec<(usize, i32)>,
    #[serde(default)]
    row_heights: Vec<(usize, i32)>,
}

impl SpreadsheetEdit {
    fn apply(self, sheet: &mut Sheet) -> bool {
        let cells_changed = sheet.cells != self.cells;
        if cells_changed || sheet.datasheet_state.as_ref() != Some(&self.state) {
            sheet.record_edit();
            sheet.cells = self.cells;
            sheet.datasheet_state = Some(self.state);
            sheet.rows = self.rows;
            sheet.columns = self.columns;
        }
        sheet.column_widths = self.column_widths
            .into_iter()
            .filter(|(i, size)| *i < sheet.columns && (25..=2000).contains(size))
            .collect();
        sheet.row_heights = self.row_heights
            .into_iter()
            .filter(|(i, size)| *i < sheet.rows && (15..=1000).contains(size))
            .collect();
        cells_changed
    }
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
    fn prepare_spreadsheet(&self, mut edit: SpreadsheetEdit) -> Result<(usize, SpreadsheetEdit)> {
        let index = self.sheets.iter().position(|sheet| sheet.id == edit.id)
            .ok_or("Worksheet no longer exists.")?;
        edit.cells = trim_cells(edit.cells);
        if edit.rows < edit.cells.len()
            || edit.cells.iter().any(|row| row.len() > edit.columns)
            || edit.rows > 1_000_000
            || edit.columns > 16_384
        {
            return Err("Invalid spreadsheet dimensions.".into());
        }
        Ok((index, edit))
    }

    fn active_mut(&mut self) -> std::result::Result<&mut Sheet, String> {
        self.sheets
            .iter_mut()
            .find(|sheet| sheet.id == self.active)
            .ok_or_else(|| "No active worksheet.".into())
    }
    fn apply(&mut self, action: Action) -> std::result::Result<WorkbookActionImpact, String> {
        let mut impact = WorkbookActionImpact::default();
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
                impact.invalidate_plots = true;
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
                impact.invalidate_plots = true;
                impact.linked_sheet = Some(sheet.id.clone());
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
            Action::Spreadsheet(edit) => {
                let (index, edit) = self.prepare_spreadsheet(edit)?;
                impact.spreadsheet_changed = Some(edit.apply(&mut self.sheets[index]));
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
                impact.invalidate_plots = true;
                impact.linked_sheet = Some(id);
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
                impact.invalidate_plots = true;
                impact.linked_sheet = Some(sheet.id.clone());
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
        Ok(impact)
    }
}
