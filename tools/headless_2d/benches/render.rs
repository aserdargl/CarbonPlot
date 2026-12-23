//! Set `CARBONPLOT_FONT` to a TrueType file where the default is missing.
use carbonplot_headless_2d::{encode_png_to, Chart, ChartOptions};
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use std::{hint::black_box, time::Duration};

fn benches(c: &mut Criterion) {
    let default = if cfg!(windows) {
        "C:/Windows/Fonts/segoeui.ttf"
    } else {
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
    };
    let path = std::env::var("CARBONPLOT_FONT").unwrap_or_else(|_| default.into());
    let Ok(font) = std::fs::read(&path) else {
        eprintln!("Skipping render benchmarks: no font at {path}. Set CARBONPLOT_FONT.");
        return;
    };
    let options = ChartOptions::default();
    let mut group = c.benchmark_group("render");
    for count in [10_000_usize, 1_000_000] {
        let x: Vec<_> = (0..count).map(|i| i as f64 / count as f64).collect();
        let y: Vec<_> = x.iter().map(|x| (x * 60.).sin()).collect();
        let chart = Chart::new(&x, &y, &font, &options).unwrap();
        group.bench_function(BenchmarkId::new("line", count), |b| {
            b.iter(|| chart.render(black_box(None)).unwrap())
        });
        group.bench_function(BenchmarkId::new("pan", count), |b| {
            b.iter(|| chart.render(black_box(Some([0.2, 0.7, -1., 1.]))).unwrap())
        });
    }
    let x = [0., 1.];
    let image = Chart::new(&x, &x, &font, &options)
        .unwrap()
        .render(None)
        .unwrap();
    group.bench_function("png", |b| {
        b.iter(|| {
            let mut output = Vec::new();
            let size = [image.width(), image.height()];
            encode_png_to(&mut output, image.data(), size, 3780, true).unwrap();
            output
        })
    });
    group.finish();
}

criterion_group! {
    name = all;
    config = Criterion::default()
        .sample_size(10)
        .warm_up_time(Duration::from_millis(300))
        .measurement_time(Duration::from_secs(1));
    targets = benches
}
criterion_main!(all);
