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
