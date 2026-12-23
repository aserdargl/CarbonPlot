use carbonplot_core::{field::FieldRequest, main_plot::*, science::linear_fit};
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use std::{hint::black_box, time::Duration};

fn benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("prepare");
    for count in [10_000_usize, 1_000_000] {
        let x: Vec<_> = (0..count).map(|i| i as f64 / 1000.).collect();
        let y: Vec<_> = x.iter().map(|x| x.sin() + x / 100.).collect();
        let entries = [SeriesEntry {
            id: "a",
            x: &x,
            y: &y,
            ..Default::default()
        }];
        group.throughput(Throughput::Elements(count as u64));
        for (name, kind) in [
            ("line", PlotKind::Line),
            ("bar", PlotKind::Bar),
            ("fit", PlotKind::ScatterFit),
            ("box", PlotKind::Box),
            ("histogram", PlotKind::Histogram),
        ] {
            let config = PlotConfig {
                kind,
                ..Default::default()
            };
            let request = PlotRequest {
                config,
                entries: &entries,
            };
            group.bench_function(BenchmarkId::new(name, count), |b| {
                b.iter(|| black_box(request).prepare().unwrap().bounds)
            });
        }
        group.bench_function(BenchmarkId::new("linear_fit", count), |b| {
            b.iter(|| linear_fit(black_box(entries[0])).unwrap())
        });
    }
    let axis: Vec<_> = (0..200).map(f64::from).collect();
    let z: Vec<_> = (0..40_000).map(|i| f64::from(i % 211).sin()).collect();
    let field = FieldRequest {
        x: &axis,
        y: &axis,
        z: &z,
    }
    .prepare()
    .unwrap();
    group.throughput(Throughput::Elements(40_000));
    group.bench_function("contours/200x200", |b| {
        b.iter(|| field.contours(black_box(10)).unwrap())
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
