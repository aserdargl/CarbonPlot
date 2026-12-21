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
