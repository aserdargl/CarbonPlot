/// Library columns preserve the workbook titles while keeping the column names distinct.
pub fn graphcalc_column_labels<'a>(x: &'a str, y: &'a str) -> [&'a str; 2] {
    let x = crate::library::trim_title(x.split('[').next().unwrap_or_default());
    let x = if x.is_empty() { "X" } else { x };
    let y = crate::library::trim_title(y);
    let y = if y.is_empty() { "Y" } else { y };
    let y = if y == x {
        if x == "Y" {
            "Value"
        } else {
            "Y"
        }
    } else {
        y
    };
    [x, y]
}

/// A pivot reads just its Y sheet. Other bindings read both source sheets.
pub fn graphcalc_required_sheets<'a>(x: &'a str, y: &'a str, pivot: bool) -> Vec<&'a str> {
    if pivot || x == y {
        vec![y]
    } else {
        vec![x, y]
    }
}
