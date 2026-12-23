use carbonplot_core::{
    error::{Axis, InputCode},
    main_plot::*,
    science::linear_fit,
    Error,
};
#[test]
fn borrowed_xy_matches_snapshot() {
    for kind in [
        PlotKind::Line,
        PlotKind::Scatter,
        PlotKind::LineMarkers,
        PlotKind::Bar,
        PlotKind::ScatterFit,
    ] {
        let x = [-2., 0., 1.];
        let entries = [SeriesEntry {
            id: "a",
            name: "A",
            x: &x,
            y: &[-3., 1., 3.],
            ..Default::default()
        }];
        let req = PlotRequest {
            config: PlotConfig {
                kind,
                ..Default::default()
            },
            entries: &entries,
        };
        let plot = req.prepare().unwrap();
        assert_eq!(plot.request.entries[0].x.as_ptr(), x.as_ptr());
        assert_eq!(
            req.snapshot().unwrap()["result"]["main_scene"]["bounds"],
            serde_json::json!(plot.bounds)
        );
        let fit = linear_fit(entries[0]).unwrap();
        assert!((fit.slope - 2.).abs() < 1e-12 && (fit.intercept - 1.).abs() < 1e-12);
    }
}
#[test]
fn input_context() {
    let mut e = SeriesEntry {
        id: "sensor",
        name: "",
        x: &[1., 2.],
        y: &[0., f64::NAN],
        ..Default::default()
    };
    assert_eq!(
        linear_fit(e),
        Err(Error::Input {
            code: InputCode::NonFinite,
            series: "sensor".into(),
            axis: Some(Axis::Y),
            index: Some(1)
        })
    );
    e.y = &[1.];
    assert!(matches!(
        linear_fit(e),
        Err(Error::Input {
            code: InputCode::LengthMismatch,
            ..
        })
    ));
    e.y = e.x;
    e.x = &[1., 1.];
    assert!(matches!(
        linear_fit(e),
        Err(Error::Input {
            code: InputCode::Singular,
            ..
        })
    ));
}

#[test]
fn fit_is_translation_and_scale_invariant() {
    for (origin, step) in [(1e12, 1.), (0., 1e-12), (0., 1e-18), (1e15, 0.125)] {
        let x = [0., 1., 2., 3., 4., 5.].map(|t| origin + step * t);
        let e = SeriesEntry {
            id: "x",
            name: "",
            x: &x,
            y: &[2., 5., 8., 11., 14., 17.],
            ..Default::default()
        };
        let f = linear_fit(e).unwrap();
        assert!((f.slope * step - 3.).abs() < 1e-13 && f.rmse < 1e-13 && f.r2 == 1.);
    }
}

#[test]
fn derived_bounds_match_for_unsorted_columns_and_fit_overshoot() {
    for kind in [PlotKind::Bar, PlotKind::ScatterFit] {
        let entries = [SeriesEntry {
            id: "a",
            name: "",
            x: &[2., 0., 1.],
            y: &[10., 0., 0.],
            ..Default::default()
        }];
        let req = PlotRequest {
            config: PlotConfig {
                kind,
                ..Default::default()
            },
            entries: &entries,
        };
        let plot = req.prepare().unwrap();
        assert_eq!(
            req.snapshot().unwrap()["result"]["main_scene"]["bounds"],
            serde_json::json!(plot.bounds)
        );
        match plot.geometry(0) {
            SeriesGeometry::Bar { width } => assert_eq!(*width, 0.75),
            SeriesGeometry::Fit { x, y } => assert!(x.len() == 100 && y[0] < 0.),
            _ => panic!(),
        }
    }
}

#[test]
fn bar_width_follows_dense_spacing_and_keeps_near_duplicates_visible() {
    let width = |x: &[f64]| {
        let y = vec![1.; x.len()];
        let entries = [SeriesEntry {
            id: "a",
            name: "",
            x,
            y: &y,
            ..Default::default()
        }];
        let request = PlotRequest {
            config: PlotConfig {
                kind: PlotKind::Bar,
                ..Default::default()
            },
            entries: &entries,
        };
        match request.prepare().unwrap().geometry(0) {
            SeriesGeometry::Bar { width } => *width,
            _ => panic!(),
        }
    };
    for step in [1., 1e-3, 1e-6, 1e-15] {
        let expected = step * 0.75;
        for x in [[0., 1., 2., 3.], [2., 0., 3., 1.]] {
            let actual = width(&x.map(|v| v * step));
            assert!((actual - expected).abs() <= expected * 1e-9, "{step:e}");
        }
    }
    assert_eq!(width(&[0., 1e-6, 1., 2.]), 0.01);
    assert_eq!(width(&[3., 3.]), 0.8);
}

fn plot<'a>(kind: PlotKind, entries: &'a [SeriesEntry<'a>]) -> PlotRequest<'a> {
    PlotRequest {
        config: PlotConfig {
            kind,
            ..Default::default()
        },
        entries,
    }
}

#[test]
fn summary_kinds_and_errors_match_the_snapshot_bounds() {
    let entries = [
        SeriesEntry {
            id: "a",
            name: "A",
            y: &[1., 2., 3., 4., 5., 40.],
            ..Default::default()
        },
        SeriesEntry {
            id: "b",
            name: "B",
            y: &[-7., -2., 3.],
            ..Default::default()
        },
    ];
    for kind in [
        PlotKind::Box,
        PlotKind::Violin,
        PlotKind::Histogram,
        PlotKind::MeanBar,
        PlotKind::MeanSd,
    ] {
        let request = plot(kind, &entries);
        let result = request.prepare().unwrap();
        assert_eq!(
            request.snapshot().unwrap()["result"]["main_scene"]["bounds"],
            serde_json::json!(result.bounds),
            "{kind:?}"
        );
        assert_eq!(
            result.categories(),
            (kind != PlotKind::Histogram).then(|| vec!["A", "B"])
        );
    }
    let entries = [SeriesEntry {
        id: "e",
        x: &[1., 2., 3.],
        y: &[4., 5., 6.],
        x_err: Some(&[0.5, f64::NAN, -1.]),
        y_err: Some(&[0., 9., 1.]),
        ..Default::default()
    }];
    for kind in [PlotKind::Line, PlotKind::Scatter, PlotKind::ScatterFit] {
        let request = plot(kind, &entries);
        let bounds = request.prepare().unwrap().bounds;
        assert_eq!(bounds, [0.5, 3., -4., 14.]);
        assert_eq!(
            request.snapshot().unwrap()["result"]["main_scene"]["bounds"],
            serde_json::json!(bounds)
        );
    }
}

#[test]
fn gaps_are_opt_in_and_excluded_from_fits() {
    let entries = [SeriesEntry {
        id: "g",
        x: &[0., 1., f64::NAN, 3.],
        y: &[1., 3., 100., 7.],
        ..Default::default()
    }];
    let mut request = plot(PlotKind::ScatterFit, &entries);
    assert!(matches!(
        request.prepare(),
        Err(Error::Input {
            code: InputCode::NonFinite,
            axis: Some(Axis::X),
            index: Some(2),
            ..
        })
    ));
    request.config.missing = MissingData::Gap;
    let result = request.prepare().unwrap();
    assert_eq!(result.bounds, [0., 3., 1., 7.]);
    assert_eq!(
        request.snapshot().unwrap()["result"]["main_scene"]["bounds"],
        serde_json::json!(result.bounds)
    );
    let nothing = [SeriesEntry {
        x: &[f64::NAN],
        y: &[1.],
        ..Default::default()
    }];
    request.entries = &nothing;
    assert!(matches!(
        request.prepare(),
        Err(Error::Input {
            code: InputCode::Empty,
            ..
        })
    ));
}

#[test]
fn log_axes_reject_or_skip_values_without_a_position() {
    let entries = [SeriesEntry {
        id: "l",
        x: &[1., 2., 3.],
        y: &[0., 10., 1000.],
        y_err: Some(&[1., 20., 1.]),
        ..Default::default()
    }];
    let mut request = plot(PlotKind::Line, &entries);
    request.config.scales[1] = AxisScale::Log10;
    assert!(matches!(
        request.prepare(),
        Err(Error::Input {
            code: InputCode::OutsideScale,
            axis: Some(Axis::Y),
            index: Some(0),
            ..
        })
    ));
    request.config.missing = MissingData::Gap;
    assert_eq!(request.prepare().unwrap().bounds, [2., 3., 10., 1001.]);
    request.config.kind = PlotKind::Bar;
    assert_eq!(request.prepare().unwrap().bounds[2], 5.);
    request.config.scales[1] = AxisScale::SymLog(0.);
    assert!(request.prepare().is_err());
    assert_eq!(AxisScale::Log10.label(6.), "1e6");
    assert_eq!(AxisScale::Log10.label(1.), "10");
    assert_eq!(AxisScale::Log10.label(2.), "100");
}

#[test]
fn histogram_checks_observations_against_the_x_scale() {
    let entries = [SeriesEntry {
        y: &[-1., 1., 2.],
        ..Default::default()
    }];
    let mut request = plot(PlotKind::Histogram, &entries);
    request.config.scales[1] = AxisScale::Log10;
    assert!(request.prepare().is_ok());
    request.config.scales = [AxisScale::Log10, AxisScale::Linear];
    assert!(matches!(
        request.prepare(),
        Err(Error::Input {
            code: InputCode::OutsideScale,
            ..
        })
    ));
}

#[test]
fn styles_reach_the_snapshot_and_automatic_colors_are_distinct() {
    let entries = [SeriesEntry {
        x: &[0., 1.],
        y: &[0., 1.],
        style: SeriesStyle {
            color: Some([1, 2, 255, 255]),
            line_width: Some(2.5),
        },
        ..Default::default()
    }];
    let snapshot = plot(PlotKind::Line, &entries).snapshot().unwrap();
    assert_eq!(
        snapshot["result"]["plot_edit"]["series"][0],
        serde_json::json!({"color": "#0102ff", "line_width": 2.5})
    );
    let colors: std::collections::BTreeSet<_> = (0..8).map(series_color).collect();
    assert_eq!(colors.len(), 8);
    assert_eq!(series_color(8), series_color(0));
}

#[test]
fn tick_labels_tell_neighbors_apart() {
    use carbonplot_core::axes::tick_labels;
    for (ticks, labels) in [
        (
            &[1000.1, 1000.2, 1000.3][..],
            &["1000.1", "1000.2", "1000.3"][..],
        ),
        (&[1.25, 1.5, 1.75], &["1.25", "1.5", "1.75"]),
        (&[-0.5, 0., 0.5], &["-0.5", "0", "0.5"]),
        (&[0.1 + 0.2, 0.4], &["0.3", "0.4"]),
        (&[0., 2e7, 4.5e7], &["0", "2e7", "4.5e7"]),
        (&[2e-9, 2.5e-9], &["2e-9", "2.5e-9"]),
        (&[9e6, 1e7], &["9e6", "1e7"]),
        (&[250.], &["250"]),
        (&[], &[]),
    ] {
        assert_eq!(tick_labels(ticks), labels);
    }
}

#[test]
fn log_axes_space_fit_samples_and_histogram_bins_by_ratio() {
    let x = [1e-3, 1e-2, 1e-1, 1., 10., 100.];
    let y = x.map(|x| 1. + 2. * x);
    let entries = [SeriesEntry {
        x: &x,
        y: &y,
        ..Default::default()
    }];
    let mut request = plot(PlotKind::ScatterFit, &entries);
    request.config.scales = [AxisScale::Log10, AxisScale::Linear];
    let result = request.prepare().unwrap();
    let SeriesGeometry::Fit { x: at, y: fitted } = result.geometry(0) else {
        panic!("expected a fit")
    };
    assert!(at.iter().filter(|x| **x < 1.).count() >= 50);
    assert_eq!((at[0], at[99]), (1e-3, 100.));
    assert!(at
        .iter()
        .zip(fitted)
        .all(|(x, y)| (y - 1. - 2. * x).abs() < 1e-9));

    for values in [&[0.2][..], &[1., 10., 100., 1000.]] {
        let entries = [SeriesEntry {
            y: values,
            ..Default::default()
        }];
        let mut request = plot(PlotKind::Histogram, &entries);
        request.config.scales = [AxisScale::Log10, AxisScale::Linear];
        let result = request.prepare().unwrap();
        let SeriesGeometry::Histogram { edges, counts } = result.geometry(0) else {
            panic!("expected bins")
        };
        assert_eq!(counts.iter().sum::<usize>(), values.len());
        assert!(edges[0] > 0. && edges[0] <= values[0] * (1. + 1e-9));
        assert!(result.bounds[0] < result.bounds[1]);
        let ratios: Vec<_> = edges.windows(2).map(|e| e[1] / e[0]).collect();
        assert!(ratios.iter().all(|r| (r / ratios[0] - 1.).abs() < 1e-9));
    }
    assert!(histogram_bar(&[]).iter().all(|v| v.is_nan()));
}
