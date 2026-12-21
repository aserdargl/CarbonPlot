use carbonplot_core::{
    error::{Axis, InputCode},
    main_plot::*,
    science::linear_fit,
    Error,
};
#[test]
fn borrowed_xy_matches_snapshot() {
    for kind in [PlotKind::Line, PlotKind::Scatter, PlotKind::LineMarkers] {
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
