use crate::coordinates::Projection;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_navigation.rs:6-23
// Source file SHA-256: a2aa95e855187f290d0a5f16aaeab868bf1ca120f2c9f917e06690ce3f3a2c72
pub fn box_bounds(
    mut projection: Projection,
    corners: [[f64; 2]; 2],
) -> Result<Option<[f64; 4]>, crate::Error> {
    projection.validate()?;
    if !corners.iter().flatten().all(|v| v.is_finite()) {
        return Ok(None);
    }
    let [left, top, width, height] = projection.rect;
    let clipped = corners.map(|[x, y]| [x.clamp(left, left + width), y.clamp(top, top + height)]);
    // A click or a thin selection must not collapse either axis.
    if (clipped[0][0] - clipped[1][0]).abs() < 4.0 || (clipped[0][1] - clipped[1][1]).abs() < 4.0 {
        return Ok(None);
    }
    // Domains already use log10 coordinates. Avoid pow/log round trips.
    projection.log_x = false;
    projection.log_y = false;
    let Some(a) = projection.map(clipped[0], true) else {
        return Ok(None);
    };
    let Some(b) = projection.map(clipped[1], true) else {
        return Ok(None);
    };
    let domain = [
        a[0].min(b[0]),
        a[0].max(b[0]),
        a[1].min(b[1]),
        a[1].max(b[1]),
    ];
    if domain[0] >= domain[1] || domain[2] >= domain[3] {
        return Ok(None);
    }
    Ok(Some(domain))
}
// Pure replacement for the PyO3 wrapper at carbon_plot_navigation.rs:25-29.
pub fn carbon_plot_box_zoom(
    projection_json: &str,
    corners: [[f64; 2]; 2],
) -> crate::Result<Option<[f64; 4]>> {
    let projection = serde_json::from_str(projection_json)
        .map_err(|e| crate::Error::Coordinates(format!("Invalid CarbonPlot projection: {e}")))?;
    box_bounds(projection, corners)
}
#[cfg(test)]
mod tests {
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_navigation_tests.rs:1-40
    // Source file SHA-256: c39564937cb49131e4ac616ec637461036576b840058317ce18bae50d953dbf9
    use super::*;

    fn projection() -> Projection {
        serde_json::from_value(serde_json::json!({"rect":[10,20,200,100],"domain":[0,10,-20,80]}))
            .unwrap()
    }

    #[test]
    fn clipped_and_reversed_drag_has_identical_bounds() {
        let p = projection();
        let expected = Some([0., 5., 30., 80.]);
        assert_eq!(
            box_bounds(p.clone(), [[-40., 20.], [110., 70.]]).unwrap(),
            expected
        );
        assert_eq!(box_bounds(p, [[110., 70.], [-40., 20.]]).unwrap(), expected);
    }

    #[test]
    fn logarithmic_domains_stay_in_axis_space() {
        let mut p = projection();
        p.log_x = true;
        p.log_y = true;
        p.domain = [-200., 200., -300., 300.];
        assert_eq!(
            box_bounds(p, [[60., 45.], [160., 95.]]).unwrap(),
            Some([-100., 100., -150., 150.])
        );
    }

    #[test]
    fn reversed_axes_and_large_origins_preserve_coordinates() {
        let mut p = projection();
        p.reverse_x = true;
        p.reverse_y = true;
        p.domain = [1e12, 1e12 + 8., -20., 80.];
        assert_eq!(
            box_bounds(p, [[10., 20.], [110., 70.]]).unwrap(),
            Some([1e12 + 4., 1e12 + 8., -20., 30.])
        );
    }

    #[test]
    fn reject_clicks_nonfinite_invalid_projection_and_break_gap() {
        let p = projection();
        for corners in [
            [[10., 20.], [13., 90.]],
            [[10., 20.], [90., 23.]],
            [[f64::NAN, 20.], [90., 90.]],
        ] {
            assert!(box_bounds(p.clone(), corners).unwrap().is_none());
        }
        let mut invalid = p.clone();
        invalid.rect[2] = 0.;
        assert!(box_bounds(invalid, [[10., 20.], [90., 90.]]).is_err());
        let broken: Projection = serde_json::from_value(serde_json::json!({"rect":[0,0,100,100],"domain":[0,10,0,100],"y_break":{"start":10,"end":90,"lower_fraction":0.4,"gap_fraction":0.2}})).unwrap();
        assert!(box_bounds(broken, [[10., 50.], [90., 90.]])
            .unwrap()
            .is_none());
    }
}
