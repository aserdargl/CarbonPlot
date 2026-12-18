use serde::Serialize;
use serde_json::{Map, Value};
use std::{env, fs, io, path::Path};

#[derive(Serialize)]
struct Entry<'a> {
    args: Vec<&'a str>,
    getter: bool,
    annotation: &'a str,
}

fn parameters(signature: &str) -> Vec<&str> {
    signature
        .match_indices(':')
        .filter_map(|(colon, _)| {
            let next = &signature[colon + 1..];
            if next.starts_with(':') {
                return None;
            }
            let prefix = &signature[..colon];
            let name = prefix
                .rsplit(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .next()?;
            (!name.is_empty() && name != "py").then_some(name)
        })
        .collect()
}

fn inventory(document: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let mut api = Map::new();
    let document = document.split("## JSON alan sözlüğü").next().unwrap_or("");
    for section in document.split("\n## ").skip(1) {
        let Some((title, body)) = section.split_once('\n') else {
            continue;
        };
        if !matches!(
            title,
            "Serbest fonksiyonlar"
                | "CarbonPlotLayout"
                | "CarbonPlotWorkbook"
                | "CarbonPlotScene3D"
        ) {
            continue;
        }
        let mut entries = Map::new();
        for block in body.split("```rust").skip(1) {
            let (signature, following) = block
                .split_once("```")
                .ok_or("Unclosed Rust signature block")?;
            let Some(signature) = signature.trim_start().strip_prefix("fn ") else {
                continue;
            };
            let (heading, tail) = signature.split_once('(').ok_or("Missing parameter list")?;
            let arguments = tail
                .match_indices("->")
                .find_map(|(offset, _)| tail[..offset].trim_end().strip_suffix(')'))
                .ok_or("Missing Rust return type")?;
            let name = heading.split('<').next().unwrap_or("").trim();
            let annotation = following
                .split("### ")
                .next()
                .unwrap_or("")
                .split_once("Python annotation: `")
                .and_then(|(_, attr)| attr.split_once('`'))
                .map_or("", |(attr, _)| attr);
            let entry = Entry {
                args: parameters(arguments),
                getter: annotation.contains("#[getter]"),
                annotation,
            };
            entries.insert(
                if name == "new" { "__new__" } else { name }.into(),
                serde_json::to_value(entry)?,
            );
        }
        if title == "CarbonPlotLayout" {
            let entry = Entry {
                args: vec![],
                getter: true,
                annotation: "field getter",
            };
            entries.insert(
                "main_transport_conversions".into(),
                serde_json::to_value(entry)?,
            );
        }
        api.insert(title.into(), Value::Object(entries));
    }
    Ok(Value::Object(api))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let check = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [arg] if arg == "--check" => true,
        _ => return Err("usage: extract_py_contract [--check]".into()),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let document = fs::read_to_string(root.join("docs/API_CONTRACT.md"))?.replace("\r\n", "\n");
    let destination = root.join("tests_py/api_contract.json");
    let result = serde_json::to_string_pretty(&inventory(&document)?)? + "\n";
    if check {
        let existing = fs::read_to_string(&destination)?.replace("\r\n", "\n");
        if existing != result {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "API contract inventory differs",
            )
            .into());
        }
    } else {
        let result = if cfg!(windows) {
            result.replace('\n', "\r\n")
        } else {
            result
        };
        fs::write(destination, result)?;
    }
    println!("PASS: API_CONTRACT Python inventory");
    Ok(())
}
