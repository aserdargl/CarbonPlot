use carbonplot_headless_2d::{encode_png, Chart, ChartOptions, ChartSeries};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let font = fs::read(args.next().ok_or("Provide a TTF font path")?)?;
    let out = PathBuf::from(args.next().ok_or("Provide an output directory")?);
    fs::create_dir_all(&out)?;

    let time: Vec<_> = (0..=1200).map(|i| i as f64 / 200.0).collect();
    let response = |rate: f64| {
        time.iter()
            .map(|&t| (-rate * t).exp() * (7.0 * t).cos())
            .collect::<Vec<_>>()
    };
    let slow = response(0.25);
    let fast = response(0.95);
    let options = ChartOptions {
        width: 1080,
        height: 440,
        title: "Damped oscillations".into(),
        x_label: "Time (s)".into(),
        y_label: "Displacement (mm)".into(),
        minor_grid: false,
        ..Default::default()
    };
    let series = [
        (&slow, "Slow decay", [23, 88, 170, 255]),
        (&fast, "Fast decay", [214, 87, 33, 255]),
    ]
    .map(|(y, name, color)| ChartSeries {
        x: &time,
        y,
        legend: Some(name.into()),
        color,
        line_width: 2.6,
        show_line: true,
        marker: None,
    });
    let chart = Chart::from_series(series, &font, &options)?;
    let pixels = chart.render(None)?;
    encode_png(
        &out.join("oscillations.png"),
        pixels.data(),
        pixels.width(),
        pixels.height(),
        options.dots_per_meter,
        true,
    )?;
    chart.write_svg(
        &mut fs::File::create(out.join("oscillations.svg"))?,
        None,
        None,
    )?;
    chart.write_pdf(
        &mut fs::File::create(out.join("oscillations.pdf"))?,
        None,
        None,
    )?;
    Ok(())
}
