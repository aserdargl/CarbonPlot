use carbonplot_core::main_plot::series_color;
#[cfg(windows)]
use carbonplot_headless_2d::LegendPosition;
use carbonplot_headless_2d::{
    encode_png, encode_png_uncompressed, Chart, ChartOptions, ChartSeries, MarkerStyle,
};
use serde::Deserialize;
use serde_json::json;
use std::io::{BufWriter, Write};
use std::{
    env,
    error::Error,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
use tiny_skia::Pixmap;

#[cfg(windows)]
mod window;

fn read_column(file: &Path) -> Result<Vec<f64>, Box<dyn Error>> {
    let bytes = fs::read(file)?;
    let (columns, tail) = bytes.as_chunks::<8>();
    if !tail.is_empty() {
        return Err("Expected little-endian f64 samples".into());
    }
    Ok(columns.iter().copied().map(f64::from_le_bytes).collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SeriesFiles {
    x: PathBuf,
    y: PathBuf,
    legend: Option<String>,
    color: Option<[u8; 4]>,
    line_width: Option<f32>,
    show_line: Option<bool>,
    marker: Option<MarkerStyle>,
}

struct OwnedSeries {
    x: Vec<f64>,
    y: Vec<f64>,
    files: SeriesFiles,
}

fn read_series(manifest: &Path) -> Result<Vec<OwnedSeries>, Box<dyn Error>> {
    let files: Vec<SeriesFiles> = serde_json::from_slice(&fs::read(manifest)?)?;
    let directory = manifest.parent().unwrap_or_else(|| Path::new("."));
    files
        .into_iter()
        .map(|files| {
            Ok(OwnedSeries {
                x: read_column(&directory.join(&files.x))?,
                y: read_column(&directory.join(&files.y))?,
                files,
            })
        })
        .collect()
}

fn series_chart<'a>(
    series: &'a [OwnedSeries],
    font: &'a [u8],
    options: &ChartOptions,
) -> Result<Chart<'a>, &'static str> {
    Chart::from_series(
        series.iter().enumerate().map(|(index, entry)| ChartSeries {
            x: &entry.x,
            y: &entry.y,
            legend: entry.files.legend.clone(),
            color: entry.files.color.unwrap_or(if index == 0 {
                options.color
            } else {
                series_color(index)
            }),
            line_width: entry.files.line_width.unwrap_or(options.line_width),
            show_line: entry.files.show_line.unwrap_or(options.show_line),
            marker: entry.files.marker,
        }),
        font,
        options,
    )
}

fn write_png(file: &Path, pixels: &Pixmap, options: &ChartOptions) -> std::io::Result<()> {
    encode_png(
        file,
        pixels.data(),
        pixels.width(),
        pixels.height(),
        options.dots_per_meter,
        true,
    )
}

fn export_chart(
    mode: &OsStr,
    chart: &Chart<'_>,
    output: &Path,
    options: &ChartOptions,
) -> Result<(), Box<dyn Error>> {
    if mode == "render" {
        write_png(output, &chart.render(None)?, options)?;
        return Ok(());
    }
    let mut data = Vec::new();
    if mode == "svg" {
        chart.write_svg(&mut data, None, None)?;
    } else {
        chart.write_pdf(&mut data, None, None)?;
    }
    let mut writer = BufWriter::new(fs::File::create(output)?);
    writer.write_all(&data)?;
    writer.flush()?;
    Ok(())
}

/// The benchmark compares against Qt's uncompressed PNG output.
fn write_raw_png(file: &Path, pixels: &Pixmap, options: &ChartOptions) -> std::io::Result<()> {
    let [width, height] = [pixels.width(), pixels.height()];
    encode_png_uncompressed(
        file,
        pixels.data(),
        width,
        height,
        options.dots_per_meter,
        true,
    )
}

fn benchmark(
    x: &[f64],
    y: &[f64],
    font: &[u8],
    options: &ChartOptions,
    output: &Path,
    snapshots: Option<(&Path, &Path)>,
) -> Result<(), Box<dyn Error>> {
    let start = Instant::now();
    let chart = Chart::new(x, y, font, options)?;
    let first = chart.render(None)?;
    let first_ms = start.elapsed().as_secs_f64() * 1000.0;
    let mut last = chart.render(Some([0.0, 90.0, -1.2, 1.2]))?;
    let mut pan_ms = Vec::with_capacity(5);
    for shift in 1..=5 {
        let shift = f64::from(shift);
        let start = Instant::now();
        let frame = chart.render(Some([shift, 90.0 + shift, -1.2, 1.2]))?;
        pan_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        last = frame;
    }

    let start = Instant::now();
    let exported = chart.render(None)?;
    write_raw_png(output, &exported, options)?;
    let png_ms = start.elapsed().as_secs_f64() * 1000.0;
    if let Some((first_path, last_path)) = snapshots {
        write_raw_png(first_path, &first, options)?;
        write_raw_png(last_path, &last, options)?;
    }
    println!(
        "{}",
        json!({
            "first_ms": first_ms, "pan_ms": pan_ms, "png_ms": png_ms,
            "png_bytes": fs::metadata(output)?.len(), "samples": x.len(),
            "auto_bounds": chart.domain(None),
        })
    );
    Ok(())
}

/// An automatic legend would jump between corners while the view moves.
#[cfg(windows)]
fn window_options(file: &Path) -> Result<ChartOptions, Box<dyn Error>> {
    let mut options: ChartOptions = serde_json::from_slice(&fs::read(file)?)?;
    if options.legend_position == LegendPosition::Auto {
        options.legend_position = LegendPosition::TopRight;
    }
    Ok(options)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    #[cfg(windows)]
    if let [mode, options, manifest, font] = args.as_slice() {
        if mode == "window" {
            let options = window_options(Path::new(options))?;
            let series = read_series(Path::new(manifest))?;
            let font = fs::read(font)?;
            return window::run(series_chart(&series, &font, &options)?, &options)
                .map_err(Into::into);
        }
    }
    #[cfg(windows)]
    if let [mode, options, x, y, font] = args.as_slice() {
        if mode == "window" {
            let options = window_options(Path::new(options))?;
            let x = read_column(Path::new(x))?;
            let y = read_column(Path::new(y))?;
            let font = fs::read(font)?;
            let chart = Chart::new(&x, &y, &font, &options)?;
            return window::run(chart, &options).map_err(Into::into);
        }
    }
    if let [mode, options, manifest, font, output] = args.as_slice() {
        if mode == "render" || mode == "svg" || mode == "pdf" {
            let options: ChartOptions = serde_json::from_slice(&fs::read(options)?)?;
            let series = read_series(Path::new(manifest))?;
            let font = fs::read(font)?;
            let chart = series_chart(&series, &font, &options)?;
            return export_chart(mode, &chart, Path::new(output), &options);
        }
    }
    let [mode, options, x, y, font, output, extra @ ..] = args.as_slice() else {
        return Err("usage: carbonplot-render-2d render|svg|pdf chart.json [series.json or x.f64 y.f64] font.ttf output; benchmark chart.json x.f64 y.f64 font.ttf output [first.png pan.png]".into());
    };
    let options: ChartOptions = serde_json::from_slice(&fs::read(options)?)?;
    let x = read_column(Path::new(x))?;
    let y = read_column(Path::new(y))?;
    let font = fs::read(font)?;
    let output = Path::new(output);

    if (mode == "render" || mode == "svg" || mode == "pdf") && extra.is_empty() {
        let chart = Chart::new(&x, &y, &font, &options)?;
        export_chart(mode, &chart, output, &options)?;
    } else if mode == "benchmark" {
        let snapshots = match extra {
            [] => None,
            [first, pan] => Some((Path::new(first), Path::new(pan))),
            _ => return Err("Specify both snapshot paths or neither".into()),
        };
        benchmark(&x, &y, &font, &options, output, snapshots)?;
    } else {
        return Err("Expected render, svg, pdf or benchmark mode".into());
    }
    Ok(())
}
