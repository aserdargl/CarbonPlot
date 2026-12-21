#![allow(clippy::type_complexity, clippy::too_many_arguments)]
use super::*;

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:1015-1073,1147-1266
// Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
// Python fingerprint, conversion counters and Py<CarbonPlotPoints> stay in host.
// Qt path encoding is replaced by the existing neutral paint elements boundary.

impl LayoutCore {
    /// Complete owned snapshot, before host transport conversion.
    pub fn main_plot_snapshot(&mut self, request: Value) -> Result<Value> {
        let request = crate::view_transform::prepare_request(request).map_err(message)?;
        let result = crate::main_plot::prepare(&request).map_err(message)?;
        self.main_pick_index = None;
        self.main_ordered_line = false;
        self.main_xyz = None;
        self.main_request = Some(request);
        self.main_result = Some(result.clone());
        Ok(result)
    }

    /// Retain all source points and paths; the host owns Python fingerprinting.
    pub fn main_plot_render_snapshot(&mut self, request: Value) -> Result<Value> {
        let request = crate::view_transform::prepare_request(request).map_err(message)?;
        if self.main_request.as_ref() == Some(&request) {
            if let Some(result) = self
                .main_result
                .as_ref()
                .filter(|r| r["result"]["main_scene"]["native_points"] == true)
            {
                return Ok(result.clone());
            }
        }
        let (mut result, paths) = crate::main_plot::prepare_render(&request).map_err(message)?;
        self.main_generation = self.main_generation.wrapping_add(1);
        if result["result"]["main_scene"]["native_points"] == true {
            result["result"]["main_scene"]["geometry_revision"] = Value::from(self.main_generation);
        }
        let scene_paths = &result["result"]["main_scene"]["paths"];
        self.main_tile_indices = paths
            .iter()
            .enumerate()
            .map(|(index, points)| {
                if scene_paths[index]["role"] == "line" {
                    crate::paint::PathTileIndex::new(points)
                } else {
                    None
                }
            })
            .collect();
        self.main_paths = paths;
        self.main_ordered_line = false;
        self.main_xyz = None;
        self.main_pick_index = if result["result"]["main_scene"]["native_points"] == true {
            crate::picking::PickIndex::new(&request)
        } else {
            None
        };
        self.main_request = Some(request);
        self.main_result = Some(result.clone());
        Ok(result)
    }

    /// Install a compact line without serializing its coordinates into JSON.
    pub fn main_plot_ordered_line(&mut self, request: Value, points: &[[f64; 2]]) -> Result<Value> {
        let mut result =
            crate::main_plot::prepare_ordered_line(&request, points).map_err(message)?;
        self.main_generation = self.main_generation.wrapping_add(1);
        result["result"]["main_scene"]["geometry_revision"] = Value::from(self.main_generation);
        self.main_pick_index = Some(crate::picking::PickIndex::from_ordered_line(points));
        self.main_paths = vec![points.iter().copied().map(Some).collect()];
        self.main_tile_indices = vec![crate::paint::PathTileIndex::new(&self.main_paths[0])];
        self.main_ordered_line = true;
        self.main_xyz = None;
        self.main_request = Some(request);
        self.main_result = Some(result.clone());
        Ok(result)
    }

    /// Keep coordinate buffers shared with inspection and 3D scene construction.
    pub fn main_plot_retained_xyz(
        &mut self,
        request: Value,
        sources: Vec<points::XyzSamples>,
    ) -> Result<Value> {
        if crate::view_transform::ViewTransform::from_config(&request["config"]).active() {
            return Err(message(
                "View transforms require 2D curves without error or band series.",
            ));
        }
        if request["entries"].as_array().map(Vec::len) != Some(sources.len()) {
            return Err(message("XYZ source count does not match scene metadata"));
        }
        let result = crate::main_plot::prepare_xyz_samples(&request, &sources, true)?;
        self.main_paths.clear();
        self.main_tile_indices.clear();
        self.main_pick_index = None;
        self.main_ordered_line = false;
        self.main_xyz = Some(sources);
        self.main_request = Some(request);
        self.main_result = Some(result.clone());
        Ok(result)
    }

    pub fn main_xyz_samples(&self) -> &[points::XyzSamples] {
        self.main_xyz.as_deref().unwrap_or_default()
    }

    pub(crate) fn restore_main_line_arrays(&mut self) {
        if self.main_ordered_line {
            let entry = &mut self.main_request.as_mut().unwrap()["entries"][0];
            let path = &self.main_paths[0];
            entry["x"] = Value::Array(path.iter().flatten().map(|p| Value::from(p[0])).collect());
            entry["y"] = Value::Array(path.iter().flatten().map(|p| Value::from(p[1])).collect());
            self.main_ordered_line = false;
        }
    }

    /// Inputs retained for the future Python points/Qt codec adapters.
    pub fn main_request(&self) -> Option<&Value> {
        self.main_request.as_ref()
    }
    pub fn main_result(&self) -> Option<&Value> {
        self.main_result.as_ref()
    }
    pub fn main_paths(&self) -> &crate::main_plot::MainPaths {
        &self.main_paths
    }

    pub fn main_plot_pick(
        &self,
        domain: [f64; 4],
        plot: [f64; 4],
        position: [f64; 2],
        radius: f64,
    ) -> Result<Option<(usize, usize, f64, f64, f64, f64)>> {
        let request = self
            .main_request
            .as_ref()
            .ok_or_else(|| message("No main scene"))?;
        Ok(match &self.main_pick_index {
            Some(index) => index.pick(request, domain, plot, position, radius),
            None => crate::paint::pick(request, domain, plot, position, radius),
        })
    }
    pub fn label_layout(
        &self,
        markers: Vec<[f64; 2]>,
        candidates: Vec<(f64, f64, String, f64)>,
        plot: [f64; 4],
    ) -> Vec<(usize, [f64; 4])> {
        crate::labels::layout(markers, candidates, plot)
    }
    pub fn main_plot_markers(
        &self,
        series: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        clip_margin: Option<f64>,
    ) -> Result<(String, Vec<f64>)> {
        let request = self
            .main_request
            .as_ref()
            .ok_or_else(|| message("No main scene"))?;
        Ok(crate::paint::marker_points(
            request,
            series,
            domain,
            plot,
            clip_margin.filter(|m| m.is_finite() && *m >= 0.),
        ))
    }
    /// Source points for Qt tiles/picture adapters. All gaps are preserved.
    pub fn main_native_path(&self, index: usize) -> Result<&[Option<[f64; 2]>]> {
        self.main_paths
            .get(index)
            .map(Vec::as_slice)
            .ok_or_else(|| message("No native path"))
    }

    pub fn main_tile_index(&self, index: usize) -> Option<&crate::paint::PathTileIndex> {
        self.main_tile_indices.get(index)?.as_ref()
    }
    /// Neutral path elements and final move index; Qt serialization stays in host.
    pub fn main_plot_path(
        &self,
        index: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        clip_margin: Option<f64>,
    ) -> Result<(Vec<(i32, [f64; 2])>, usize)> {
        let result = self
            .main_result
            .as_ref()
            .ok_or_else(|| message("No main scene"))?;
        if result["result"]["main_scene"]["native_points"] == true {
            let points = self.main_native_path(index)?;
            let clipped;
            let points = match clip_margin.filter(|m| m.is_finite() && *m >= 0.) {
                Some(m) => {
                    clipped = crate::paint::clipped_points(points, domain, plot, m);
                    &clipped
                }
                None => points,
            };
            Ok(crate::paint::path_elements(
                points.iter().copied(),
                domain,
                plot,
            ))
        } else {
            let points = &result["result"]["main_scene"]["paths"][index]["points"];
            Ok(crate::paint::path_elements(
                points
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| p[0].as_f64().zip(p[1].as_f64()).map(|(x, y)| [x, y])),
                domain,
                plot,
            ))
        }
    }
    pub fn main_plot_marker_stamp(
        &self,
        series: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        margin: f64,
        sprite: &[u8],
        sprite_size: [usize; 2],
        anchor: [f64; 2],
        size: [usize; 2],
        dpr: f64,
    ) -> Result<Option<Vec<u8>>> {
        let request = self
            .main_request
            .as_ref()
            .ok_or_else(|| message("No main scene"))?;
        let large = request["entries"][series]["x"]
            .as_array()
            .is_some_and(|x| x.len() >= crate::paint::DENSE_STAMP_MIN_MARKERS);
        if !large {
            return Ok(None);
        }
        let (_, points) = crate::paint::marker_points(request, series, domain, plot, Some(margin));
        if points.len() / 2 < crate::paint::DENSE_STAMP_MIN_MARKERS {
            return Ok(None);
        }
        Ok(crate::paint::stamp_markers(
            &points,
            sprite,
            sprite_size[0],
            sprite_size[1],
            anchor,
            size[0],
            size[1],
            dpr,
        ))
    }
}
