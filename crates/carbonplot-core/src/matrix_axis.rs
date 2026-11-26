use serde_json::{json, Value};

pub(crate) fn numeric_positions(labels: &[String]) -> Option<Vec<f64>> {
    let positions: Vec<f64> = labels
        .iter()
        .map(|label| label.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    let first = *positions.first()?;
    let last = *positions.last()?;
    if positions.len() < 2
        || !positions.iter().all(|value| value.is_finite())
        || !(last - first).is_finite()
        || first == last
        || !positions
            .windows(2)
            .all(|pair| (pair[0] < pair[1]) == (first < last) && pair[0] != pair[1])
    {
        return None;
    }
    Some(positions)
}

/// Express physical knots as fractions in the original order.
pub(crate) fn field_knots(labels: &[String]) -> Option<Vec<f64>> {
    let values = numeric_positions(labels)?;
    let first = values[0];
    let span = values[values.len() - 1] - first;
    let knots: Vec<f64> = values
        .into_iter()
        .map(|value| (value - first) / span)
        .collect();
    let end = (knots.len() - 1) as f64;
    (!knots
        .iter()
        .enumerate()
        .all(|(i, knot)| (*knot - i as f64 / end).abs() <= f64::EPSILON * 4.))
    .then_some(knots)
}

/// Map uniformly sampled physical space back into the original knot lattice.
pub(crate) fn field_index(knots: Option<&[f64]>, fraction: f64) -> f64 {
    let Some(knots) = knots else { return fraction };
    let right = knots
        .partition_point(|knot| *knot <= fraction)
        .clamp(1, knots.len() - 1);
    let left = right - 1;
    let local = (fraction - knots[left]) / (knots[right] - knots[left]);
    (left as f64 + local) / (knots.len() - 1) as f64
}

pub(crate) fn plan(labels: &[String], cell_edges: bool, manual: Option<[f64; 2]>) -> Value {
    let count = labels.len();
    if count == 0 {
        return json!({});
    }
    let physical = numeric_positions(labels);
    let numeric = physical.is_some();
    let values = physical.unwrap_or_else(|| (0..count).map(|i| i as f64).collect());
    let first = values[0];
    let last = values[count - 1];
    let descending = first > last;
    let mut edges = vec![];
    if cell_edges {
        if count == 1 {
            edges.extend([-0.5, 0.5]);
        } else {
            edges.push(first - (values[1] - first) / 2.);
            edges.extend(
                values
                    .windows(2)
                    .map(|pair| pair[0] + (pair[1] - pair[0]) / 2.),
            );
            edges.push(last + (last - values[count - 2]) / 2.);
        }
    }
    let mut ends = if cell_edges {
        [edges[0], edges[count]]
    } else if count == 1 {
        [0., 1.]
    } else {
        [first, last]
    };
    if !ends.iter().all(|value| value.is_finite()) || !(ends[1] - ends[0]).is_finite() {
        ends = [first, last];
        if cell_edges {
            edges[0] = first;
            edges[count] = last;
        }
    }
    let automatic = [ends[0].min(ends[1]), ends[0].max(ends[1])];
    let domain = manual
        .filter(|[min, max]| {
            numeric && min.is_finite() && max.is_finite() && min < max && (max - min).is_finite()
        })
        .unwrap_or(automatic);
    let norm = |value: f64| {
        // Off-screen geometry has no use for an unbounded pixel position.
        let ratio = ((value - domain[0]) / (domain[1] - domain[0])).clamp(-1e9, 1e9);
        if descending {
            1. - ratio
        } else {
            ratio
        }
    };
    json!({
        "numeric": numeric, "descending": descending, "values": values,
        "auto": automatic, "domain": domain,
        "centers": values.iter().map(|v| norm(*v)).collect::<Vec<_>>(),
        "edges": edges.into_iter().map(norm).collect::<Vec<_>>(),
        "extent": ends.map(norm),
    })
}
