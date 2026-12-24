//! Time to draw a million samples: `speed [limit in milliseconds]`.
//! With a limit, a slower median ends with an error.
use carbonplot_headless_2d::{
    encode_png_to,
    layer::{Layer, Pen},
    spec::PageSpec,
    Chart, ChartOptions, MarkerStyle, SANS,
};
use std::{error::Error, hint::black_box, time::Instant};

const COUNT: usize = 1_000_000;
const BLUE: [u8; 4] = [37, 99, 235, 255];

fn noise(count: usize, mut state: u64) -> Vec<f64> {
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as f64 / (1_u64 << 31) as f64
    };
    (0..count).map(|_| next() + next() + next()).collect()
}

/// Median milliseconds.
fn time<T>(mut run: impl FnMut() -> T) -> f64 {
    let mut times: Vec<_> = (0..15)
        .map(|_| {
            let start = Instant::now();
            black_box(run());
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn main() -> Result<(), Box<dyn Error>> {
    let limit: Option<f64> = std::env::args().nth(1).map(|v| v.parse()).transpose()?;
    let x: Vec<_> = (0..COUNT).map(|v| v as f64).collect();
    let [a, b] = [noise(COUNT, 1), noise(COUNT, 2)];
    let options = ChartOptions::default();
    let mut slowest = 0_f64;
    for (name, layer) in [
        ("line", Layer::line(&x, &a, Pen::new(BLUE, 1.5))),
        (
            "scatter",
            Layer::markers(&a, &b, MarkerStyle::default(), BLUE),
        ),
    ] {
        let prepare = || Chart::from_layers(vec![layer.clone()], SANS, &options);
        let chart = prepare()?;
        let image = chart.render(None)?;
        let encode = || {
            let mut png = Vec::new();
            let size = [image.width(), image.height()];
            encode_png_to(&mut png, image.data(), size, 3780, true).map(|()| png.len())
        };
        let parts = [
            time(|| prepare().map(|_| ())),
            time(|| chart.render(None)),
            time(encode),
        ];
        println!(
            "{name:8} prepare {:6.2}  draw {:6.2}  png {:6.2} ms",
            parts[0], parts[1], parts[2]
        );
        slowest = slowest.max(parts[0] + parts[1]);
    }
    let page = PageSpec::parse(r#"{"layers":[{"kind":"line","x":[0,1],"y":[0,1]}]}"#)?;
    let small = time(|| page.prepare(SANS).and_then(|p| Ok(p.render(1.)?)));
    println!("small    chart {small:.2} ms");
    if limit.is_some_and(|limit| slowest > limit) {
        return Err(format!("{slowest:.1} ms is over the limit").into());
    }
    Ok(())
}
