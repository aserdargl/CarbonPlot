pub enum Geometry {
    Circle,
    Rectangle([f64; 4]),
    Polygon(Vec<[f64; 2]>),
}

pub fn workspace_style(shape: &str, size: f64) -> Option<(u8, f64)> {
    let style = match shape {
        "none" => return None,
        "square" => 1,
        "diamond" => 2,
        "triangle" => 3,
        _ => 0,
    };
    Some((style, size / 2.))
}

pub fn workspace_stride(total: usize, requested: usize) -> usize {
    total.div_ceil(requested.max(1)).max(1)
}

pub fn geometry(shape: i64, [x, y]: [f64; 2], radius: f64) -> Geometry {
    match shape {
        0 => Geometry::Circle,
        1 => {
            let r = radius * 0.88;
            Geometry::Rectangle([x - r, y - r, 2. * r, 2. * r])
        }
        2 => {
            let r = radius * 1.12;
            Geometry::Polygon(vec![[x, y - r], [x + r, y], [x, y + r], [x - r, y]])
        }
        3 => {
            let r = radius * 1.12;
            Geometry::Polygon(vec![
                [x, y - r],
                [x + r * 0.95, y + r * 0.78],
                [x - r * 0.95, y + r * 0.78],
            ])
        }
        _ => {
            // Unit vertices at -90° + 72°k from the approved Qt adapter.
            const PENTAGON: [[f64; 2]; 5] = [
                [6.123233995736766e-17, -1.],
                [0.9510565162951535, -0.3090169943749474],
                [0.5877852522924731, 0.8090169943749475],
                [-0.587785252292473, 0.8090169943749475],
                [-0.9510565162951536, -0.3090169943749473],
            ];
            Geometry::Polygon(
                PENTAGON
                    .iter()
                    .map(|[u, v]| [x + radius * u, y + radius * v])
                    .collect(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_workspace_marker_geometry_and_selection_are_preserved() {
        assert_eq!(workspace_style("triangle", 9.), Some((3, 4.5)));
        assert_eq!(workspace_style("none", 9.), None);
        assert_eq!(workspace_stride(11, 4), 3);
        assert_eq!(workspace_stride(0, 0), 1);
        let Geometry::Polygon(points) = geometry(2, [5., 8.], 2.) else {
            panic!("missing diamond")
        };
        let r = 2. * 1.12;
        assert_eq!(
            points,
            [[5., 8. - r], [5. + r, 8.], [5., 8. + r], [5. - r, 8.]]
        );
    }
}
