pub fn trim_title(value: &str) -> &str {
    value.trim_matches(|ch: char| ch.is_whitespace() || ('\u{001c}'..='\u{001f}').contains(&ch))
}

pub fn column_titles<'a>(
    x_override: &'a str,
    y_override: &'a str,
    suggested_x: &'a str,
    suggested_y: &'a str,
) -> [&'a str; 2] {
    let x_override = trim_title(x_override);
    let y_override = trim_title(y_override);
    let x = trim_title(suggested_x.split('[').next().unwrap_or_default());
    let y = trim_title(suggested_y);
    [
        if !x_override.is_empty() {
            x_override
        } else if x.is_empty() {
            "X"
        } else {
            x
        },
        if !y_override.is_empty() {
            y_override
        } else if y.is_empty() {
            "Value"
        } else {
            y
        },
    ]
}

pub fn dataset_title(banner: &str, series: &str) -> String {
    let banner = trim_title(banner);
    let series = trim_title(series);
    if banner.is_empty() {
        series.to_owned()
    } else {
        format!("{banner} - {series}")
    }
}

pub fn format_table_float(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value.fract() == 0. && value.abs() < 1e15 {
        return (value as i64).to_string();
    }
    crate::numeric::format_general(value, 12)
}

pub fn join_table_fields(fields: impl IntoIterator<Item = String>) -> String {
    fields
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}
