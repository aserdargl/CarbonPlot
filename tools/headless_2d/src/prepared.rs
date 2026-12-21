//! Owned coordinates for transformed XY columns and core scene outlines.
use crate::{Chart, ChartOptions};
use carbonplot_core::main_plot;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default)]
pub enum AxisScale {
    #[default]
    Linear,
    Log10,
    /// sign(x) * ln(1 + |x| / threshold).
    SymLog(f64),
}

impl AxisScale {
    fn forward(self, v: f64) -> Result<f64, &'static str> {
        let value = match self {
            Self::Linear => v,
            Self::Log10 => v.log10(),
            Self::SymLog(t) if t.is_finite() && t > 0. => v.signum() * (v.abs() / t).ln_1p(),
            Self::SymLog(_) => return Err("Expected a finite positive symlog threshold"),
        };
        value
            .is_finite()
            .then_some(value)
            .ok_or("Sample outside axis domain")
    }

    pub(crate) fn label(self, v: f64) -> String {
        let raw = match self {
            Self::Linear => return carbonplot_core::axes::main_tick_label(v, 0, 0),
            Self::Log10 => 10f64.powf(v),
            Self::SymLog(t) => v.signum() * v.abs().exp_m1() * t,
        };
        if raw == 0. {
            "0".into()
        } else if !(0.001..1e5).contains(&raw.abs()) {
            format!("{raw:.3e}")
        } else {
            format!("{raw:.5}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .into()
        }
    }
}

pub struct PreparedChart {
    x: Vec<f64>,
    y: Vec<f64>,
    scales: [AxisScale; 2],
}

impl PreparedChart {
    /// Transform once before repeated rendering. Manual views use transformed coordinates.
    pub fn scaled(x: &[f64], y: &[f64], scales: [AxisScale; 2]) -> Result<Self, &'static str> {
        if x.len() != y.len() || x.is_empty() {
            return Err("Expected equally sized nonempty columns");
        }
        let convert = |values: &[f64], scale: AxisScale| {
            values
                .iter()
                .map(|&v| scale.forward(v))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(Self {
            x: convert(x, scales[0])?,
            y: convert(y, scales[1])?,
            scales,
        })
    }

    /// Outline preview of a single series. Uses core binning, distributions and error geometry.
    pub fn outlines(request: &Value) -> carbonplot_core::Result<Self> {
        use carbonplot_core::Error;
        if request["entries"].as_array().map(Vec::len) != Some(1)
            || !matches!(request["config"]["plot_type"].as_i64(), Some(3..=7))
            || request["entries"][0]["z"].is_array()
        {
            return Err(Error::MainPlot(
                "Expected one bar, box, violin, histogram or error series".into(),
            ));
        }
        let snapshot = main_plot::prepare(request)?;
        let scene = &snapshot["result"]["main_scene"];
        let mut x = Vec::new();
        let mut y = Vec::new();
        for key in ["fills", "paths"] {
            for path in scene[key].as_array().into_iter().flatten() {
                for point in path["points"].as_array().into_iter().flatten() {
                    x.push(point[0].as_f64().unwrap_or(f64::NAN));
                    y.push(point[1].as_f64().unwrap_or(f64::NAN));
                }
                x.push(f64::NAN);
                y.push(f64::NAN);
            }
        }
        if !x.iter().any(|v| v.is_finite()) {
            return Err(Error::MainPlot("Empty scene geometry".into()));
        }
        Ok(Self {
            x,
            y,
            scales: [AxisScale::Linear; 2],
        })
    }

    pub fn chart<'a>(
        &'a self,
        font: &'a [u8],
        options: &ChartOptions,
    ) -> Result<Chart<'a>, &'static str> {
        let mut chart = Chart::new(&self.x, &self.y, font, options)?;
        chart.scales = self.scales;
        Ok(chart)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled_ticks() {
        let scales = [AxisScale::Log10, AxisScale::SymLog(2.)];
        let data = PreparedChart::scaled(&[1., 100.], &[-2., 2.], scales).unwrap();
        assert_eq!(data.x, [0., 2.]);
        assert_eq!(scales[1].label(data.y[0]), "-2");
        assert!(PreparedChart::scaled(&[0.], &[1.], scales).is_err());
    }
    #[cfg(windows)]
    #[test]
    fn borrowed_plot_renders() {
        use main_plot::*;
        let font = std::fs::read("C:/Windows/Fonts/arial.ttf").unwrap();
        let request = PlotRequest {
            config: PlotConfig::default(),
            entries: &[SeriesEntry {
                id: "a",
                name: "A",
                x: &[0., 1.],
                y: &[1., 2.],
            }],
        };
        let mut frames = Vec::new();
        for kind in [
            PlotKind::Line,
            PlotKind::Bar,
            PlotKind::ScatterFit,
            PlotKind::Scatter,
        ] {
            let request = PlotRequest {
                config: PlotConfig {
                    kind,
                    ..request.config
                },
                ..request
            };
            let result = request.prepare().unwrap();
            let chart = Chart::from_plot(&result, &font, &ChartOptions::default()).unwrap();
            assert_eq!(chart.domain(None), result.bounds);
            let image = chart.render(None).unwrap();
            assert!(frames
                .iter()
                .all(|old: &Vec<u8>| old.as_slice() != image.data()));
            frames.push(image.take());
        }
    }

    #[test]
    fn core_outlines() {
        for mode in 3..=7 {
            let request = serde_json::json!({"config":{"plot_type":mode},"entries":[{"id":"a","name":"A","x":[1,2,3,4,5],"y":[3,5,2,4,7],"y_err":[1,1,1,1,1],"style":{}}]});
            let data = PreparedChart::outlines(&request).unwrap();
            assert_eq!(data.x.len(), data.y.len());
            assert!(data.x.last().unwrap().is_nan());
            #[cfg(windows)]
            {
                let font = std::fs::read("C:/Windows/Fonts/arial.ttf").unwrap();
                data.chart(&font, &ChartOptions::default())
                    .unwrap()
                    .render(None)
                    .unwrap();
            }
        }
    }
}
