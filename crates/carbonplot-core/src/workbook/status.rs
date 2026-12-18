use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct AnalysisStatusRequest {
    empty: bool,
    ok: bool,
    message: String,
    banner: String,
    manual: bool,
    block: [usize; 4],
    numeric_x: bool,
    x_unit: String,
    categories: usize,
    active_series: usize,
    points: usize,
    log_y: bool,
    non_positive: i64,
    omitted: [i64; 3],
    break_note: String,
    replicate_note: String,
    fit_notes: Vec<String>,
    totals_note: String,
}

pub fn analysis_status(request: Value, language: &str) -> super::Result<(String, String, bool)> {
    let request: AnalysisStatusRequest = serde_json::from_value(request).map_err(super::message)?;
    if request.empty {
        return Ok((request.message.clone(), request.message, false));
    }

    let turkish = language == "TR";
    let mode = if request.numeric_x {
        let numeric = if turkish { "Sayısal X" } else { "Numeric X" };
        if request.x_unit.is_empty() {
            numeric.into()
        } else {
            format!("{numeric} [{}]", request.x_unit)
        }
    } else if turkish {
        "Kategorik X".into()
    } else {
        "Categorical X".into()
    };
    let address = if request.manual {
        if turkish {
            "Özel X/Y aralıkları"
        } else {
            "Custom X/Y ranges"
        }
        .into()
    } else {
        super::range_address(request.block)
    };
    let matrix_info = [address.as_str(), &request.banner, &mode]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ");

    let [x_omit, y1_omit, y2_omit] = request.omitted;
    let total_omit = x_omit + y1_omit + y2_omit;
    let AnalysisStatusRequest {
        active_series,
        categories,
        points,
        non_positive,
        ..
    } = request;
    let mut status = if !request.ok {
        request.message
    } else {
        let primary = if request.log_y && non_positive > 0 && x_omit == 0 && y2_omit == 0 {
            if turkish {
                format!("Log Y aktif: ≤ 0 olan {non_positive} nokta logaritmik ölçekte gizlendi.")
            } else {
                format!("Log Y active: {non_positive} non-positive point(s) omitted on log axis.")
            }
        } else if total_omit > 0 {
            if turkish {
                format!("Logaritmik ölçek aktif: ≤ 0 olan {total_omit} nokta gizlendi.")
            } else {
                format!("Log scale active: {total_omit} non-positive point(s) omitted.")
            }
        } else if request.manual {
            if turkish {
                format!("{active_series} seri · {points} nokta ({mode}).")
            } else {
                format!("{active_series} series · {points} points ({mode}).")
            }
        } else if turkish {
            format!("{active_series} seri × {categories} koşul hazır ({mode}).")
        } else {
            format!("{active_series} series × {categories} conditions ready ({mode}).")
        };
        let fit_notes = request
            .fit_notes
            .into_iter()
            .take(2)
            .collect::<Vec<_>>()
            .join("; ");
        [
            primary,
            request.break_note,
            request.replicate_note,
            fit_notes,
        ]
        .into_iter()
        .filter(|note| !note.is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ")
    };
    if !request.totals_note.is_empty() {
        status.push('\n');
        status.push_str(&request.totals_note);
    }
    Ok((status, matrix_info, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn analysis_status_preserves_omission_priority_notes_and_empty_tooltip() {
        let mut request = json!({
            "empty": false, "ok": true, "message": "No plot", "banner": "Matrix",
            "manual": false, "block": [1, 26, 5, 27], "numeric_x": true, "x_unit": "mm",
            "categories": 4, "active_series": 2, "points": 7,
            "log_y": true, "non_positive": 3, "omitted": [0, 2, 0],
            "break_note": "Break", "replicate_note": "Replicates",
            "fit_notes": ["Fit A", "Fit B", "Fit C"], "totals_note": "Totals"
        });
        let (status, matrix, tooltip) = analysis_status(request.clone(), "EN").unwrap();
        assert_eq!(status, "Log Y active: 3 non-positive point(s) omitted on log axis.  ·  Break  ·  Replicates  ·  Fit A; Fit B\nTotals");
        assert_eq!(matrix, "AA2:AB6  ·  Matrix  ·  Numeric X [mm]");
        assert!(tooltip);

        request["omitted"] = json!([2, 0, 3]);
        let (status, _, _) = analysis_status(request.clone(), "TR").unwrap();
        assert!(status.starts_with("Logaritmik ölçek aktif: ≤ 0 olan 5 nokta gizlendi."));

        request["ok"] = json!(false);
        assert_eq!(
            analysis_status(request.clone(), "EN").unwrap().0,
            "No plot\nTotals"
        );
        request["empty"] = json!(true);
        assert_eq!(
            analysis_status(request, "EN").unwrap(),
            ("No plot".into(), "No plot".into(), false)
        );
    }
}
