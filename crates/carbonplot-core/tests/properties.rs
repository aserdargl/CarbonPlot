//! Randomized invariants for plot preparation, fits and fields.
use carbonplot_core::{axes::main_grid_ticks, field::FieldRequest, main_plot::*, science};
use proptest::{collection::vec, prelude::*};

const KINDS: [PlotKind; 10] = [
    PlotKind::Line,
    PlotKind::Scatter,
    PlotKind::LineMarkers,
    PlotKind::Bar,
    PlotKind::ScatterFit,
    PlotKind::Box,
    PlotKind::Violin,
    PlotKind::Histogram,
    PlotKind::MeanBar,
    PlotKind::MeanSd,
];

/// Any bit pattern, weighted toward ordinary magnitudes.
fn value() -> impl Strategy<Value = f64> {
    prop_oneof![
        4 => -1e3..1e3,
        1 => (-300.0..300.0_f64).prop_map(|e| 10_f64.powf(e)),
        1 => any::<f64>(),
        1 => prop_oneof![Just(0.), Just(f64::NAN), Just(f64::INFINITY), Just(f64::MIN_POSITIVE)],
    ]
}

fn scale() -> impl Strategy<Value = AxisScale> {
    prop_oneof![
        Just(AxisScale::Linear),
        Just(AxisScale::Log10),
        (1e-3..1e3).prop_map(AxisScale::SymLog),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(512) })]

    #[test]
    fn any_columns_give_finite_enclosing_bounds_or_an_error(
        points in vec((value(), value(), value()), 0..40),
        kind in prop::sample::select(&KINDS[..]),
        scales in [scale(), scale()],
        gaps in any::<bool>(),
    ) {
        let x: Vec<_> = points.iter().map(|p| p.0).collect();
        let y: Vec<_> = points.iter().map(|p| p.1).collect();
        let errors: Vec<_> = points.iter().map(|p| p.2).collect();
        let entries = [SeriesEntry { x: &x, y: &y, y_err: Some(&errors), ..Default::default() }];
        let missing = if gaps { MissingData::Gap } else { MissingData::Reject };
        let config = PlotConfig { kind, scales, missing, ..Default::default() };
        if let Ok(plot) = (PlotRequest { config, entries: &entries }).prepare() {
            let [x0, x1, y0, y1] = plot.bounds;
            prop_assert!(x0 < x1 && y0 < y1 && (x1 - x0).is_finite() && (y1 - y0).is_finite());
            let scales = plot.scales();
            prop_assert!(scales[0].accepts(x0) && scales[1].accepts(y0));
            if !kind.is_summary() {
                for (&x, &y) in x.iter().zip(&y) {
                    if scales[0].accepts(x) && scales[1].accepts(y) {
                        prop_assert!((x0..=x1).contains(&x) && (y0..=y1).contains(&y));
                    }
                }
            }
        }
    }

    #[test]
    fn complete_columns_have_the_same_bounds_with_and_without_gaps(
        points in vec((1e-3..1e3_f64, 1e-3..1e3_f64), 1..40),
        kind in prop::sample::select(&KINDS[..]),
        scales in [scale(), scale()],
    ) {
        let x: Vec<_> = points.iter().map(|p| p.0).collect();
        let y: Vec<_> = points.iter().map(|p| p.1).collect();
        let entries = [SeriesEntry { x: &x, y: &y, ..Default::default() }];
        let bounds = |missing| {
            let config = PlotConfig { kind, scales, missing, ..Default::default() };
            PlotRequest { config, entries: &entries }.prepare().map(|p| p.bounds).ok()
        };
        prop_assert_eq!(bounds(MissingData::Reject), bounds(MissingData::Gap));
    }

    #[test]
    fn histogram_counts_every_observation(y in vec(-1e6..1e6_f64, 1..200)) {
        let entries = [SeriesEntry { y: &y, ..Default::default() }];
        let config = PlotConfig { kind: PlotKind::Histogram, ..Default::default() };
        if let Ok(plot) = (PlotRequest { config, entries: &entries }).prepare() {
            let SeriesGeometry::Histogram { edges, counts } = plot.geometry(0) else {
                panic!("expected a histogram")
            };
            prop_assert_eq!(counts.iter().sum::<usize>(), y.len());
            prop_assert_eq!(edges.len(), counts.len() + 1);
        }
    }

    #[test]
    fn exact_lines_are_recovered(
        slope in -1e3..1e3_f64,
        intercept in -1e3..1e3_f64,
        x in vec(-1e3..1e3_f64, 3..50),
    ) {
        let low = x.iter().copied().fold(f64::INFINITY, f64::min);
        let high = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        prop_assume!(high - low > 1.);
        let y: Vec<_> = x.iter().map(|x| slope * x + intercept).collect();
        let fit = science::linear_fit(SeriesEntry { x: &x, y: &y, ..Default::default() }).unwrap();
        prop_assert!((fit.slope - slope).abs() < 1e-7);
        prop_assert!((fit.intercept - intercept).abs() < 1e-4);
    }

    #[test]
    fn scales_round_trip(v in 1e-6..1e6_f64, scale in scale()) {
        let back = scale.invert(scale.transform(v));
        prop_assert!((back - v).abs() <= v * 1e-9);
    }

    #[test]
    fn ticks_stay_sorted_inside_the_axis(low in -1e9..1e9_f64, exponent in -6.0..9.0_f64) {
        let high = low + 10_f64.powf(exponent);
        // Neighboring ticks coincide once the span nears f64 resolution.
        prop_assume!(high - low > low.abs() * 1e-12);
        let grid = serde_json::json!({"x_tick": 5, "x_grid_subdivisions": 2});
        for axis in ["x", "y"] {
            let (major, minor) = main_grid_ticks(&grid, axis, low, high, 800., 500.);
            prop_assert!(major.len() + minor.len() < 1000);
            for ticks in [major, minor] {
                let slack = (high - low) * 1e-6;
                prop_assert!(ticks.iter().all(|t| (low - slack..=high + slack).contains(t)));
                prop_assert!(ticks.windows(2).all(|p| p[0] < p[1]));
            }
        }
    }

    #[test]
    fn contour_bands_cover_the_grid_once(
        columns in 2..7_usize,
        z in vec(-100.0..100.0_f64, 42),
        bands in 1..12_usize,
    ) {
        let rows = z.len() / columns;
        let x: Vec<_> = (0..columns).map(|i| i as f64).collect();
        let y: Vec<_> = (0..rows).map(|i| i as f64).collect();
        let field = FieldRequest { x: &x, y: &y, z: &z[..rows * columns] }.prepare().unwrap();
        let contours = field.contours(bands).unwrap();
        let area = |p: &Vec<[f64; 2]>| {
            let next = p.iter().cycle().skip(1);
            p.iter().zip(next).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() / 2.
        };
        let total: f64 = contours.bands.iter().flatten().map(area).sum();
        let expected = ((rows - 1) * (columns - 1)) as f64;
        prop_assert!((total - expected).abs() < 1e-9, "{total} {expected}");
    }
}
