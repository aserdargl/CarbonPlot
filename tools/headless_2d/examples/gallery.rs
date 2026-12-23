//! Every chart family in one figure: `gallery <font.ttf> <output directory>`.
use carbonplot_core::{field::FieldRequest, main_plot::*};
use carbonplot_headless_2d::{
    encode_png, Chart, ChartOptions, FieldOptions, FieldStyle, LegendPosition, MarkerStyle, Panels,
};
use std::{env, error::Error, fs, path::PathBuf};

/// Deterministic, roughly normal observations.
fn observations(count: usize, center: f64, spread: f64) -> Vec<f64> {
    let mut state = 7_u64;
    let mut uniform = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 11) as f64 / (1_u64 << 53) as f64
    };
    (0..count)
        .map(|_| center + spread * ((0..12).map(|_| uniform()).sum::<f64>() - 6.))
        .collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let font = fs::read(args.next().ok_or("Provide a TTF font path")?)?;
    let out = PathBuf::from(args.next().ok_or("Provide an output directory")?);
    fs::create_dir_all(&out)?;
    let options = |x: &str, y: &str| ChartOptions {
        x_label: x.into(),
        y_label: y.into(),
        minor_grid: false,
        line_width: 1.8,
        marker: Some(MarkerStyle {
            diameter: 6.,
            ..Default::default()
        }),
        ..Default::default()
    };
    let config = |title, kind| PlotConfig {
        title,
        kind,
        ..Default::default()
    };

    let time: Vec<_> = (0..200).map(|i| f64::from(i) / 20.).collect();
    let waves: Vec<Vec<f64>> = (0..5)
        .map(|k| {
            time.iter()
                .enumerate()
                // Series three lost its signal for a while.
                .map(|(i, t)| match (k, i) {
                    (2, 60..=90) => f64::NAN,
                    _ => (t - f64::from(k) * 0.5).sin() + f64::from(k),
                })
                .collect()
        })
        .collect();
    let names = ["Ch 1", "Ch 2", "Ch 3", "Ch 4", "Ch 5"];
    let lines: Vec<_> = waves
        .iter()
        .zip(names)
        .map(|(y, name)| SeriesEntry {
            id: name,
            name,
            x: &time,
            y,
            ..Default::default()
        })
        .collect();
    let mut line_config = config("Automatic colors and a gap", PlotKind::Line);
    line_config.missing = MissingData::Gap;

    let groups = [
        observations(120, 10., 1.),
        observations(120, 12., 2.),
        observations(120, 9., 0.6),
    ];
    let samples: Vec<_> = groups
        .iter()
        .zip(["Control", "Treatment", "Recovery after 24 h"])
        .map(|(y, name)| SeriesEntry {
            id: name,
            name,
            y,
            ..Default::default()
        })
        .collect();

    let concentration = [0.1, 0.3, 1., 3., 10., 30., 100., 300., 1000.];
    let response = concentration.map(|c: f64| 900. * c / (c + 20.) + 1.);
    let error = response.map(|v| v * 0.25);
    let dose = [SeriesEntry {
        id: "dose",
        name: "Response",
        x: &concentration,
        y: &response,
        y_err: Some(&error),
        ..Default::default()
    }];
    let mut dose_config = config("Log axes and error bars", PlotKind::LineMarkers);
    dose_config.scales = [AxisScale::Log10; 2];

    let axis: Vec<_> = (0..41).map(|i| f64::from(i) / 10. - 2.).collect();
    let field: Vec<_> = axis
        .iter()
        .flat_map(|y| {
            axis.iter()
                .map(move |x| (x * 2.).sin() * (y * 1.5).cos() - x * y / 4.)
        })
        .collect();
    let field = FieldRequest {
        x: &axis,
        y: &axis,
        z: &field,
    }
    .prepare()?;

    let mut charts = Vec::new();
    for (config, entries, x, y) in [
        (line_config, &lines[..], "Time (s)", "Offset signal (V)"),
        (dose_config, &dose[..], "Concentration (nM)", "Response"),
        (config("Box plot", PlotKind::Box), &samples[..], "", "Value"),
        (
            config("Violin plot", PlotKind::Violin),
            &samples[..],
            "",
            "Value",
        ),
        (
            config("Mean and SD", PlotKind::MeanSd),
            &samples[..],
            "",
            "Value",
        ),
        (
            config("Histogram", PlotKind::Histogram),
            &samples[..2],
            "Value",
            "Count",
        ),
    ] {
        let plot = PlotRequest { config, entries }.prepare()?;
        let mut options = options(x, y);
        if entries.len() == lines.len() {
            // Five offset waves leave no free corner.
            options.legend_position = LegendPosition::OutsideRight;
        }
        charts.push(Chart::from_plot(&plot, &font, &options)?);
    }
    for (title, style) in [
        ("Heatmap", FieldStyle::Heatmap),
        ("Filled contours", FieldStyle::Contour(10)),
    ] {
        let mut chart = options("x (mm)", "y (mm)");
        chart.title = title.into();
        let style = FieldOptions {
            style,
            ..Default::default()
        };
        charts.push(Chart::from_field(&field, &font, &chart, &style)?);
    }
    let panels = Panels::new(charts, 2, [1200, 1600])?;
    let pixels = panels.render(1.)?;
    let [width, height] = [pixels.width(), pixels.height()];
    encode_png(
        &out.join("gallery.png"),
        pixels.data(),
        width,
        height,
        3780,
        true,
    )?;
    panels.write_svg(&mut fs::File::create(out.join("gallery.svg"))?)?;
    panels.write_pdf(&mut fs::File::create(out.join("gallery.pdf"))?)?;
    Ok(())
}
