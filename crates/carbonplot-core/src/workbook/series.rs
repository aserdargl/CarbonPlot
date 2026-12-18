use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type Ranges = BTreeMap<String, [i32; 4]>;
type Sheets = BTreeMap<String, Option<String>>;

#[derive(Deserialize)]
struct Submission {
    name: String,
    own_x: bool,
    original: Value,
    ranges: Ranges,
    original_ranges: Ranges,
    sheets: Sheets,
    original_sheets: Sheets,
}

pub fn series_submission(request: Value, language: &str) -> super::Result<Value> {
    let mut request: Submission = serde_json::from_value(request).map_err(super::message)?;
    let name = crate::library::trim_title(&request.name);
    let keep_pivot = !request.original["pivot"].is_null()
        && request.own_x
        && request.ranges == request.original_ranges
        && request.sheets == request.original_sheets;
    let error = if language == "TR" {
        "Seri adını, yatay veriyi ve seri değerlerini seçin."
    } else {
        "Choose a series name, horizontal data and series values."
    };
    if name.is_empty() {
        return Ok(json!({"definition": null, "error": error}));
    }
    if keep_pivot {
        request.original["name"] = Value::from(name);
        return Ok(json!({"definition": request.original, "error": ""}));
    }
    let (Some(x), Some(y), Some(x_sheet), Some(y_sheet)) = (
        request.ranges.get("X"),
        request.ranges.get("Y"),
        request.sheets.get("X"),
        request.sheets.get("Y"),
    ) else {
        return Ok(json!({"definition": null, "error": error}));
    };
    Ok(json!({
        "definition": {"name": name, "x_range": x, "y_range": y, "x_sheet": x_sheet, "y_sheet": y_sheet},
        "error": "",
    }))
}

pub fn series_membership_after_commit(
    mut disabled: BTreeSet<String>,
    mut y2: BTreeSet<String>,
    previous: Option<&str>,
    new: &str,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let was_disabled = previous.is_some_and(|name| disabled.contains(name));
    let was_y2 = previous.is_some_and(|name| y2.contains(name));
    disabled.remove(new);
    if let Some(previous) = previous {
        disabled.remove(previous);
        y2.remove(previous);
    }
    if was_disabled {
        disabled.insert(new.into());
    }
    if was_y2 {
        y2.insert(new.into());
    }
    (disabled, y2)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum MembershipEdit {
    Remove {
        name: String,
    },
    ReplaceDisabled {
        names: BTreeSet<String>,
    },
    Visibility {
        name: String,
        visible: bool,
    },
    ToggleVisibility {
        name: String,
        groups: Vec<(String, Vec<String>)>,
    },
    Y2 {
        names: Vec<String>,
        assigned: Option<bool>,
    },
}

pub fn edit_series_membership(
    mut disabled: BTreeSet<String>,
    mut y2: BTreeSet<String>,
    action: Value,
) -> super::Result<(BTreeSet<String>, BTreeSet<String>)> {
    let action = serde_json::from_value(action).map_err(super::message)?;
    match action {
        MembershipEdit::Remove { name } => {
            disabled.remove(&name);
            y2.remove(&name);
        }
        MembershipEdit::ReplaceDisabled { names } => disabled = names,
        MembershipEdit::Visibility { name, visible } => {
            set_membership(&mut disabled, [name], !visible);
        }
        MembershipEdit::ToggleVisibility { name, groups } => {
            let names = groups
                .into_iter()
                .find_map(|(group, members)| (group == name).then_some(members))
                .filter(|members| !members.is_empty())
                .unwrap_or_else(|| vec![name]);
            let assign = names.iter().any(|name| !disabled.contains(name));
            set_membership(&mut disabled, names, assign);
        }
        MembershipEdit::Y2 { names, assigned } => {
            let assign = assigned.unwrap_or_else(|| names.iter().any(|name| !y2.contains(name)));
            set_membership(&mut y2, names, assign);
        }
    }
    Ok((disabled, y2))
}

fn set_membership(
    members: &mut BTreeSet<String>,
    names: impl IntoIterator<Item = String>,
    assign: bool,
) {
    if assign {
        members.extend(names);
    } else {
        for name in names {
            members.remove(&name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_membership_preserves_unrelated_flags_across_group_toggles_and_removal() {
        let names = |values: &[&str]| values.iter().map(|value| value.to_string()).collect();
        let toggle = json!({"action": "toggle_visibility", "name": "replicates", "groups": [["replicates", ["a", "b"]]]});
        let (disabled, y2) =
            edit_series_membership(names(&["a", "c"]), names(&["a", "c"]), toggle.clone()).unwrap();
        assert_eq!(disabled, names(&["a", "b", "c"]));
        let (disabled, y2) = edit_series_membership(disabled, y2, toggle).unwrap();
        assert_eq!(disabled, names(&["c"]));
        let (disabled, y2) = edit_series_membership(
            disabled,
            y2,
            json!({"action": "y2", "names": ["a", "b"], "assigned": null}),
        )
        .unwrap();
        assert_eq!(y2, names(&["a", "b", "c"]));
        let (disabled, y2) =
            edit_series_membership(disabled, y2, json!({"action": "remove", "name": "c"})).unwrap();
        assert!(disabled.is_empty());
        assert_eq!(y2, names(&["a", "b"]));
    }

    #[test]
    fn editing_a_pivot_name_preserves_binding_and_changed_range_replaces_it() {
        let mut request = json!({
            "name": "  Renamed  ", "own_x": true,
            "original": {"name": "Old", "pivot": {"source_index": 2}, "id": "preserved"},
            "ranges": {"X": [0, 0, 2, 0], "Y": [0, 1, 2, 1]},
            "original_ranges": {"X": [0, 0, 2, 0], "Y": [0, 1, 2, 1]},
            "sheets": {"X": "source", "Y": "target"}, "original_sheets": {"X": "source", "Y": "target"},
        });
        let preserved = series_submission(request.clone(), "EN").unwrap();
        assert_eq!(preserved["definition"]["id"], "preserved");
        assert_eq!(preserved["definition"]["pivot"]["source_index"], 2);
        assert_eq!(preserved["definition"]["name"], "Renamed");

        request["ranges"]["X"] = json!([2, 0, 4, 0]);
        let changed = series_submission(request, "EN").unwrap();
        assert!(changed["definition"].get("pivot").is_none());
        assert_eq!(changed["definition"]["x_range"], json!([2, 0, 4, 0]));
        assert_eq!(changed["definition"]["y_sheet"], "target");
    }
}
