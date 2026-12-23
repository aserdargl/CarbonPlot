use png::{ColorType, Decoder, Transformations, Unit};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env,
    error::Error,
    fs,
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SIZE: (u32, u32) = (960, 600);
const BASELINE: &[&str] = &[
    "plot/plot_carbon_main.py",
    "plot/plot_carbon_main_paint.py",
    "plot/plot_carbon_canvas.py",
    "plot/plot_carbon_dense_line.py",
    "export/graph_export_writer_mixin.py",
    "export/graph_export_raster_renderer.py",
];

struct Args {
    datenburg: PathBuf,
    renderer: PathBuf,
    font: PathBuf,
    output: PathBuf,
    counts: Vec<usize>,
    repeats: usize,
    warmups: usize,
}

impl Args {
    fn parse() -> Result<Self> {
        let mut args = env::args_os().skip(1).peekable();
        let usage = "usage: compare_qt DATENBURG RENDERER FONT OUTPUT [--counts N ...] [--repeats N] [--warmups N]";
        let cwd = env::current_dir()?;
        let mut result = Self {
            datenburg: cwd.join(args.next().ok_or(usage)?),
            renderer: cwd.join(args.next().ok_or(usage)?),
            font: cwd.join(args.next().ok_or(usage)?),
            output: cwd.join(args.next().ok_or(usage)?),
            counts: vec![10_000, 100_000, 1_000_000],
            repeats: 9,
            warmups: 2,
        };
        while let Some(flag) = args.next() {
            match flag.to_str() {
                Some("--counts") => {
                    result.counts.clear();
                    while args
                        .peek()
                        .is_some_and(|value| !value.to_string_lossy().starts_with("--"))
                    {
                        result
                            .counts
                            .push(args.next().unwrap().to_string_lossy().parse()?);
                    }
                    if result.counts.is_empty() {
                        return Err("Pass at least one sample count".into());
                    }
                }
                Some("--repeats") => {
                    result.repeats = args.next().ok_or(usage)?.to_string_lossy().parse()?
                }
                Some("--warmups") => {
                    result.warmups = args.next().ok_or(usage)?.to_string_lossy().parse()?
                }
                _ => return Err(usage.into()),
            }
        }
        if result.repeats == 0 || result.counts.iter().any(|&count| count < 2) {
            return Err("Pass a positive repeat count and at least two samples per dataset".into());
        }
        Ok(result)
    }
}

struct Qt {
    child: Child,
    input: Option<BufWriter<ChildStdin>>,
    output: BufReader<ChildStdout>,
}

impl Qt {
    fn start(args: &Args) -> Result<Self> {
        let python = env::var_os("DATENBURG_PYTHON")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                args.datenburg.join(if cfg!(windows) {
                    ".venv/Scripts/python.exe"
                } else {
                    ".venv/bin/python"
                })
            });
        let mut child = Command::new(python)
            .arg("-B")
            .arg(args.datenburg.join("tools/carbonplot_qt_benchmark.py"))
            .current_dir(&args.datenburg)
            .env(
                "MPLCONFIGDIR",
                args.output.join(if cfg!(windows) {
                    "mpl-cache_x"
                } else {
                    "mpl-cache"
                }),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = BufWriter::new(child.stdin.take().unwrap());
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self {
            child,
            input: Some(input),
            output,
        })
    }

    fn read<T: serde::de::DeserializeOwned>(&mut self) -> Result<T> {
        let mut line = String::new();
        if self.output.read_line(&mut line)? == 0 {
            return Err("The Qt reference host exited before returning a result".into());
        }
        Ok(serde_json::from_str(&line)?)
    }

    fn trial(
        &mut self,
        fixture: &Fixture,
        output: &Path,
        frames: &Option<[PathBuf; 2]>,
    ) -> Result<Trial> {
        let input = self
            .input
            .as_mut()
            .ok_or("The Qt reference host is closed")?;
        serde_json::to_writer(
            &mut *input,
            &json!({
                "x": fixture.x, "y": fixture.y, "export": output, "snapshots": frames,
            }),
        )?;
        input.write_all(b"\n")?;
        input.flush()?;
        self.read()
    }

    fn finish(mut self) -> Result<()> {
        drop(self.input.take());
        let status = self.child.wait()?;
        if !status.success() {
            return Err(format!("The Qt reference host exited with {status}").into());
        }
        Ok(())
    }
}

impl Drop for Qt {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Trial {
    first_ms: f64,
    pan_ms: Vec<f64>,
    png_ms: f64,
    png_bytes: u64,
    samples: usize,
    auto_bounds: [f64; 4],
}

struct Fixture {
    x: PathBuf,
    y: PathBuf,
    hash: String,
}

fn data(count: usize, output: &Path) -> Result<Fixture> {
    let suffix = if cfg!(windows) { "-data_x" } else { "-data" };
    let directory = output.join(format!("{count}{suffix}"));
    fs::create_dir_all(&directory)?;
    let x = directory.join("x.f64");
    let y = directory.join("y.f64");
    let step = 100. / (count - 1) as f64;
    let x_values = (0..count).map(|i| {
        if i + 1 == count {
            100.
        } else {
            i as f64 * step
        }
    });
    let mut hash = Sha256::new();
    for (index, file) in [&x, &y].into_iter().enumerate() {
        let mut writer = BufWriter::new(fs::File::create(file)?);
        for value in x_values.clone() {
            let value = if index == 0 {
                value
            } else {
                value.sin() + 0.07 * (5. * value).cos()
            };
            let bytes = value.to_le_bytes();
            hash.update(bytes);
            writer.write_all(&bytes)?;
        }
        writer.flush()?;
    }
    Ok(Fixture {
        x,
        y,
        hash: format!("{:x}", hash.finalize()),
    })
}

fn rust_trial(
    args: &Args,
    chart: &Path,
    fixture: &Fixture,
    target: &Path,
    frames: &Option<[PathBuf; 2]>,
) -> Result<Trial> {
    let mut command = Command::new(&args.renderer);
    command
        .arg("benchmark")
        .arg(chart)
        .arg(&fixture.x)
        .arg(&fixture.y)
        .arg(&args.font)
        .arg(target);
    if let Some(frames) = frames {
        command.args(frames);
    }
    if let Some(windows) = env::var_os("WINDIR").filter(|_| cfg!(windows)) {
        let windows = PathBuf::from(windows);
        command.env(
            "PATH",
            env::join_paths([windows.join("System32"), windows])?,
        );
    }
    let result = command.output()?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
    }
    Ok(serde_json::from_slice(&result.stdout)?)
}

fn image(path: &Path, export: bool) -> Result<Vec<[u8; 4]>> {
    let mut decoder = Decoder::new(BufReader::new(fs::File::open(path)?));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;
    let info = reader.info();
    if (info.width, info.height) != SIZE {
        return Err(format!("Unexpected frame size: {}", path.display()).into());
    }
    if export
        && (info.color_type != ColorType::Rgba
            || !info.pixel_dims.is_some_and(|density| {
                density.unit == Unit::Meter
                    && [density.xppu, density.yppu]
                        .into_iter()
                        .all(|value| (f64::from(value) * 0.0254 - 96.).abs() <= 0.021)
            }))
    {
        return Err(format!("Invalid RGBA export or pixel density: {}", path.display()).into());
    }
    let mut bytes = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("PNG output size overflow")?
    ];
    let frame = reader.next_frame(&mut bytes)?;
    let bytes = &bytes[..frame.buffer_size()];
    match frame.color_type {
        ColorType::Rgba => Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect()),
        ColorType::Rgb => Ok(bytes
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2], 255])
            .collect()),
        _ => Err(format!("Unsupported frame color type: {}", path.display()).into()),
    }
}

fn compare(reference: &[[u8; 4]], candidate: &[[u8; 4]], step: &str) -> Value {
    let mask = |pixels: &[[u8; 4]]| {
        pixels
            .iter()
            .map(|p| i16::from(p[2]) - i16::from(p[0]) > 28)
            .collect::<Vec<_>>()
    };
    let first = mask(reference);
    let second = mask(candidate);
    let mut error = 0u64;
    let mut different = 0;
    let mut alpha = 0;
    for (&a, &b) in reference.iter().zip(candidate) {
        error += a
            .into_iter()
            .zip(b)
            .map(|(x, y)| u64::from(x.abs_diff(y)))
            .sum::<u64>();
        different += usize::from(a != b);
        alpha += usize::from(a[3] != b[3]);
    }
    let nearby = |from: &[bool], to: &[bool]| {
        let (width, height) = (SIZE.0 as usize, SIZE.1 as usize);
        let mut total = 0;
        let mut matched = 0;
        for (index, _) in from.iter().enumerate().filter(|(_, on)| **on) {
            let x = index % width;
            let y = index / width;
            total += 1;
            let found = (y.saturating_sub(1)..=(y + 1).min(height - 1)).any(|row| {
                (x.saturating_sub(1)..=(x + 1).min(width - 1))
                    .any(|column| to[row * width + column])
            });
            matched += usize::from(found);
        }
        (total, (total > 0).then(|| matched as f64 / total as f64))
    };
    let (qt_count, qt_match) = nearby(&first, &second);
    let (rust_count, rust_match) = nearby(&second, &first);
    json!({
        "step":step, "mae_rgba":error as f64 / (reference.len() * 4) as f64,
        "different_pixels":different, "alpha_mismatches":alpha,
        "qt_curve_pixels":qt_count, "rust_curve_pixels":rust_count,
        "qt_to_rust_within_1px":qt_match, "rust_to_qt_within_1px":rust_match,
    })
}

#[allow(clippy::too_many_arguments)]
fn run_trial(
    args: &Args,
    qt: &mut Qt,
    chart: &Path,
    fixture: &Fixture,
    samples: usize,
    index: &str,
    engine: &str,
    save: bool,
) -> Result<Trial> {
    let prefix = format!("{samples}-{index}-{engine}");
    let export = args.output.join(format!("{prefix}-export.png"));
    let frames =
        save.then(|| ["first", "pan"].map(|step| args.output.join(format!("{prefix}-{step}.png"))));
    let trial = if engine == "qt" {
        qt.trial(fixture, &export, &frames)?
    } else {
        rust_trial(args, chart, fixture, &export, &frames)?
    };
    if trial.samples != samples {
        return Err("A renderer did not retain all input samples".into());
    }
    if save {
        image(&export, true)?;
    } else {
        fs::remove_file(export)?;
    }
    Ok(trial)
}

fn digest(path: &Path) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

fn main() -> Result<()> {
    let args = Args::parse()?;
    fs::create_dir_all(&args.output)?;
    let chart = args.output.join("chart.json");
    fs::write(
        &chart,
        serde_json::to_vec_pretty(&json!({"legend":"Sample","legend_position":"top_right"}))?,
    )?;
    let baseline = BASELINE
        .iter()
        .map(|name| Ok((*name, digest(&args.datenburg.join(name))?)))
        .collect::<Result<std::collections::BTreeMap<_, _>>>()?;
    let mut qt = Qt::start(&args)?;
    let mut summary: Value = qt.read()?;
    summary["baseline_source"] = serde_json::to_value(&baseline)?;
    summary["renderer_sha256"] = json!(digest(&args.renderer)?);
    summary["font_sha256"] = json!(digest(&args.font)?);
    let mut frames = Vec::new();
    for &count in &args.counts {
        let fixture = data(count, &args.output)?;
        for engine in ["qt", "rust"] {
            for warmup in 0..args.warmups {
                run_trial(
                    &args,
                    &mut qt,
                    &chart,
                    &fixture,
                    count,
                    &format!("warmup-{warmup}"),
                    engine,
                    false,
                )?;
            }
        }
        let mut trials = Vec::new();
        for index in 0..args.repeats {
            let order = if index % 2 == 0 {
                ["qt", "rust"]
            } else {
                ["rust", "qt"]
            };
            let mut result = std::collections::BTreeMap::new();
            for engine in order {
                result.insert(
                    engine,
                    run_trial(
                        &args,
                        &mut qt,
                        &chart,
                        &fixture,
                        count,
                        &index.to_string(),
                        engine,
                        index == 0,
                    )?,
                );
            }
            if result["qt"].auto_bounds != result["rust"].auto_bounds {
                return Err(format!("Automatic bounds differ for {count} samples").into());
            }
            println!(
                "{count} {index} Qt {:.2} ms / Rust {:.2} ms",
                result["qt"].first_ms, result["rust"].first_ms
            );
            trials.push(result);
        }
        let mut diffs = Vec::new();
        for step in ["first", "pan", "export"] {
            let first = image(
                &args.output.join(format!("{count}-0-qt-{step}.png")),
                step == "export",
            )?;
            let second = image(
                &args.output.join(format!("{count}-0-rust-{step}.png")),
                step == "export",
            )?;
            diffs.push(compare(&first, &second, step));
        }
        frames.push(
            json!({"samples":count,"source_sha256":fixture.hash,"trials":trials,"diff":diffs}),
        );
        summary["frames"] = json!(&frames);
        let mut stable = true;
        for (name, original) in &baseline {
            stable &= digest(&args.datenburg.join(name))? == *original;
        }
        summary["baseline_source_stable"] = json!(stable);
        fs::write(
            args.output.join("paired.json"),
            serde_json::to_vec_pretty(&summary)?,
        )?;
    }
    qt.finish()
}
