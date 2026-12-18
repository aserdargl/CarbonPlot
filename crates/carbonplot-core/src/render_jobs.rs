//! File transport for deferred, toolkit-independent render plans.
use crate::{labels, layout::LayoutCore, numeric::display_value, units::UnitResolver};
use serde::Deserialize;
use std::{collections::HashMap, fs, io, path::Path};

#[derive(Deserialize)]
struct LabelRequest {
    markers: Vec<[f64; 2]>,
    labels: Vec<(f64, f64, String, f64)>,
    plot: [f64; 4],
}

#[derive(Deserialize)]
struct CurveRequest {
    labels: Vec<(String, f64)>,
    plot: [f64; 4],
}

#[derive(Default)]
pub struct CurveLabelInputs {
    ids: HashMap<String, u32>,
    labels: Vec<String>,
}

impl CurveLabelInputs {
    pub fn append(&mut self, projected: Vec<[f64; 2]>, values: Vec<f64>) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.append_to(&mut bytes, projected, values)?;
        Ok(bytes)
    }

    pub fn append_to(
        &mut self,
        bytes: &mut Vec<u8>,
        projected: Vec<[f64; 2]>,
        values: Vec<f64>,
    ) -> io::Result<()> {
        if projected.len() != values.len() {
            return Err(invalid(
                "Curve label coordinates and values have different lengths",
            ));
        }
        bytes.reserve(projected.len() * 20);
        for ([x, y], value) in projected.into_iter().zip(values) {
            let text = display_value(value, 4);
            let id = if let Some(&id) = self.ids.get(&text) {
                id
            } else {
                let id = u32::try_from(self.labels.len()).map_err(invalid)?;
                self.labels.push(text.clone());
                self.ids.insert(text, id);
                id
            };
            bytes.extend(x.to_le_bytes());
            bytes.extend(y.to_le_bytes());
            bytes.extend(id.to_le_bytes());
        }
        Ok(())
    }

    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    pub fn layout<E: From<io::Error>>(
        &self,
        widths: Vec<f64>,
        plot: [f64; 4],
        points: &[u8],
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<Vec<(String, [f64; 4])>, E> {
        if widths.len() != self.labels.len() {
            return Err(invalid("Incomplete CarbonPlot curve label widths").into());
        }
        let request = CurveRequest {
            labels: self.labels.iter().cloned().zip(widths).collect(),
            plot,
        };
        curve_layout_checked(request, points, check)
    }
}

pub fn write_plan(
    layout: &LayoutCore,
    units: &dyn UnitResolver,
    method: &str,
    source: &Path,
    destination: &Path,
) -> io::Result<()> {
    let output = match method {
        "axis_plan_json" => layout
            .axis_plan_json(&fs::read_to_string(source)?, units)
            .map_err(invalid)?
            .into_bytes(),
        "science_plan_json" => layout
            .science_plan_json(&fs::read_to_string(source)?, units)
            .map_err(invalid)?
            .into_bytes(),
        "label_layout" => {
            let request: LabelRequest = read_request(source)?;
            serde_json::to_vec(&labels::layout(
                request.markers,
                request.labels,
                request.plot,
            ))
            .map_err(invalid)?
        }
        "curve_labels" => {
            let request = read_request(source)?;
            let points = fs::read(source.with_extension("points"))?;
            serde_json::to_vec(&curve_layout(request, &points)?).map_err(invalid)?
        }
        _ => return Err(invalid(format!("Unknown CarbonPlot plan: {method}"))),
    };
    fs::write(destination, output)
}

fn invalid(error: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

fn read_request<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    serde_json::from_reader(io::BufReader::new(fs::File::open(path)?)).map_err(invalid)
}

fn curve_layout(request: CurveRequest, points: &[u8]) -> io::Result<Vec<(String, [f64; 4])>> {
    curve_layout_checked(request, points, &mut || Ok(()))
}

fn curve_layout_checked<E: From<io::Error>>(
    request: CurveRequest,
    points: &[u8],
    check: &mut impl FnMut() -> Result<(), E>,
) -> Result<Vec<(String, [f64; 4])>, E> {
    // Each record carries X and Y as little-endian doubles and a u32 label id.
    let (records, remainder) = points.as_chunks::<20>();
    if !remainder.is_empty() {
        return Err(invalid("Incomplete CarbonPlot curve label point").into());
    }
    let mut markers = Vec::with_capacity(records.len());
    let mut candidates = Vec::with_capacity(records.len());
    let mut names = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        if index % 4096 == 0 {
            check()?;
        }
        let x = f64::from_le_bytes(record[..8].try_into().unwrap());
        let y = f64::from_le_bytes(record[8..16].try_into().unwrap());
        let id = u32::from_le_bytes(record[16..].try_into().unwrap()) as usize;
        let (label, width) = request
            .labels
            .get(id)
            .ok_or_else(|| invalid("Unknown CarbonPlot curve label id"))?;
        markers.push([x, y]);
        candidates.push((x, y, label.clone(), *width));
        names.push(id);
    }
    Ok(
        labels::layout_checked(markers, candidates, request.plot, check)?
            .into_iter()
            .map(|(index, rect)| (request.labels[names[index]].0.clone(), rect))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_input_batches_reuse_rounded_labels_in_source_order() {
        let mut input = CurveLabelInputs::default();
        let first = input
            .append(vec![[10., 20.], [30., 40.]], vec![1.0001, 1234.])
            .unwrap();
        let second = input
            .append(vec![[50., 60.], [70., 80.]], vec![1.0002, 1e-5])
            .unwrap();
        assert_eq!(input.labels(), ["1", "1,234", "1e-05"]);
        assert_eq!(&first[..8], &10_f64.to_le_bytes());
        assert_eq!(first[16], 0);
        assert_eq!(first[36], 1);
        assert_eq!(second[16], 0);
        assert_eq!(second[36], 2);
        assert!(input.append(vec![], vec![0.]).is_err());
    }

    #[test]
    fn curve_label_packets_validate_before_placement() {
        let request = || CurveRequest {
            labels: vec![("Δ".to_owned(), 9.)],
            plot: [0., 0., 100., 100.],
        };
        let mut bytes = [0_u8; 20];
        bytes[..8].copy_from_slice(&50_f64.to_le_bytes());
        bytes[8..16].copy_from_slice(&50_f64.to_le_bytes());
        assert_eq!(
            curve_layout(request(), &bytes).unwrap(),
            [("Δ".to_owned(), [45.5, 30.5, 9., 13.])]
        );
        assert!(curve_layout(request(), &bytes[..19]).is_err());
        bytes[16] = 1;
        assert!(curve_layout(request(), &bytes).is_err());
    }
}
