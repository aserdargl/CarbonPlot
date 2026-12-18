use crate::coordinates::Projection;
use std::collections::HashMap;

pub type Bounds = [f64; 4];
pub type AxisRanges = [Option<[f64; 2]>; 2];

pub struct AxisGroupMember {
    pub key: String,
    pub group: String,
    pub view_identity: Option<String>,
    pub automatic: Option<[f64; 2]>,
    pub manual: Option<[f64; 2]>,
}

pub struct AxisGroupState {
    pub members: Vec<Option<String>>,
    pub automatic: [f64; 2],
    pub manual: Option<[f64; 2]>,
    pub viewport: Option<[f64; 2]>,
}

pub fn resolve_axis_groups(
    members: Vec<AxisGroupMember>,
    previous: &HashMap<String, AxisGroupState>,
) -> Vec<(String, Vec<String>, AxisGroupState)> {
    let mut order = Vec::new();
    let mut groups = HashMap::<String, Vec<AxisGroupMember>>::new();
    for member in members {
        groups
            .entry(member.group.clone())
            .or_insert_with(|| {
                order.push(member.group.clone());
                Vec::new()
            })
            .push(member);
    }
    order
        .into_iter()
        .filter_map(|group| {
            let members = groups.remove(&group)?;
            let automatic = members
                .iter()
                .filter_map(|member| member.automatic)
                .filter(|[low, high]| low.is_finite() && high.is_finite() && low < high)
                .reduce(|[low, high], [next_low, next_high]| {
                    [low.min(next_low), high.max(next_high)]
                })?;
            let manual = members.iter().find_map(|member| member.manual);
            let (keys, identities) = members
                .into_iter()
                .map(|member| (member.key, member.view_identity))
                .unzip();
            let viewport = previous.get(&group).and_then(|old| {
                (old.members == identities && old.automatic == automatic && old.manual == manual)
                    .then_some(old.viewport)
                    .flatten()
            });
            Some((
                group,
                keys,
                AxisGroupState {
                    members: identities,
                    automatic,
                    manual,
                    viewport,
                },
            ))
        })
        .collect()
}

pub fn replace_axes(mut bounds: Bounds, replacement: Bounds, replace: [bool; 2]) -> Bounds {
    for (axis, replace) in replace.into_iter().enumerate() {
        if replace {
            let offset = axis * 2;
            bounds[offset..offset + 2].copy_from_slice(&replacement[offset..offset + 2]);
        }
    }
    bounds
}

pub fn linked_view_plan(
    defaults: Bounds,
    requested: Option<Bounds>,
    linked: [bool; 2],
) -> (Option<Bounds>, AxisRanges) {
    let Some(view) = requested else {
        return (None, [None, None]);
    };
    let local = replace_axes(view, defaults, linked);
    let shared = std::array::from_fn(|axis| {
        let offset = axis * 2;
        let pair = [view[offset], view[offset + 1]];
        (linked[axis] && pair != defaults[offset..offset + 2]).then_some(pair)
    });
    ((local != defaults).then_some(local), shared)
}

#[cfg(test)]
#[test]
fn linked_view_keeps_local_changes_and_clears_default_ranges() {
    let defaults = [0., 10., -10., 10.];
    let requested = [2., 8., -4., 4.];
    assert_eq!(
        linked_view_plan(defaults, Some(requested), [true, false]),
        (Some([0., 10., -4., 4.]), [Some([2., 8.]), None]),
    );
    assert_eq!(
        linked_view_plan(defaults, Some(requested), [true, true]),
        (None, [Some([2., 8.]), Some([-4., 4.])]),
    );
    assert_eq!(
        linked_view_plan(defaults, None, [true, false]),
        (None, [None, None])
    );
}

pub fn pan_bounds(
    [x0, x1, y0, y1]: [f64; 4],
    [dx, dy]: [f64; 2],
    [width, height]: [f64; 2],
    [reverse_x, reverse_y]: [bool; 2],
) -> [f64; 4] {
    let dx = -dx * (x1 - x0) / width.max(1.0);
    let dy = dy * (y1 - y0) / height.max(1.0);
    let dx = if reverse_x { -dx } else { dx };
    let dy = if reverse_y { -dy } else { dy };
    [x0 + dx, x1 + dx, y0 + dy, y1 + dy]
}

pub fn wheel_zoom_bounds(
    domain: [f64; 4],
    [left, top, width, height]: [f64; 4],
    [x, y]: [f64; 2],
    [reverse_x, reverse_y]: [bool; 2],
    angle: i32,
    pixels: i32,
) -> Option<[f64; 4]> {
    let steps = if angle != 0 {
        f64::from(angle) / 120.0
    } else {
        f64::from(pixels) / 80.0
    };
    let factor = 0.86_f64.powf(steps);
    let rx = (x - left) / width.max(1.0);
    let ry = 1.0 - (y - top) / height.max(1.0);
    let rx = if reverse_x { 1.0 - rx } else { rx };
    let ry = if reverse_y { 1.0 - ry } else { ry };
    let [x0, x1, y0, y1] = domain;
    let cx = x0 + rx * (x1 - x0);
    let cy = y0 + ry * (y1 - y0);
    let bounds = [
        cx - (cx - x0) * factor,
        cx + (x1 - cx) * factor,
        cy - (cy - y0) * factor,
        cy + (y1 - cy) * factor,
    ];
    (bounds.iter().all(|value| value.is_finite())
        && bounds[0] < bounds[1]
        && bounds[2] < bounds[3]
        && bounds != domain)
        .then_some(bounds)
}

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
