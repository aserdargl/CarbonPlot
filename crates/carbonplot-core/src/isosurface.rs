//! Indexed, full-resolution contours on a rectilinear XYZ grid.
//! Adjacent voxels share their interpolated edge vertex, including exact-level endpoints.
use std::collections::HashMap;

#[path = "isosurface_cases.rs"]
mod cases;

pub type ContourMesh = (Vec<[f64; 3]>, Vec<[usize; 3]>);

pub fn contour(axes: [&[f64]; 3], values: &[f64], level: f64) -> Result<ContourMesh, String> {
    let [nx, ny, nz] = axes.map(|a| a.len());
    if axes
        .iter()
        .any(|axis| axis.len() < 2 || axis.iter().any(|v| !v.is_finite()))
        || nx.checked_mul(ny).and_then(|n| n.checked_mul(nz)) != Some(values.len())
        || !level.is_finite()
    {
        return Err("Invalid isosurface dimensions, coordinates or level".into());
    }
    let offsets = [
        0,
        1,
        nz,
        nz + 1,
        ny * nz,
        ny * nz + 1,
        ny * nz + nz,
        ny * nz + nz + 1,
    ];
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let mut cache = HashMap::new();
    for x in 0..nx - 1 {
        for y in 0..ny - 1 {
            for z in 0..nz - 1 {
                let base = (x * ny + y) * nz + z;
                let scalars = offsets.map(|offset| values[base + offset]);
                if scalars.iter().any(|s| !s.is_finite()) {
                    continue;
                }
                let mask = scalars
                    .iter()
                    .enumerate()
                    .fold(0, |bits, (i, v)| bits | (usize::from(*v >= level) << i));
                for face in cases::FACES[mask] {
                    let ids = face.map(|edge| {
                        let [a, b] = cases::EDGES[edge as usize];
                        let t = (level - scalars[a]) / (scalars[b] - scalars[a]);
                        let i = base + offsets[a];
                        let j = base + offsets[b];
                        let key = if scalars[a] == level {
                            (i, i)
                        } else if scalars[b] == level {
                            (j, j)
                        } else {
                            (i, j)
                        };
                        *cache.entry(key).or_insert_with(|| {
                            let point = std::array::from_fn(|axis| {
                                let bit = 2 - axis;
                                let origin = [x, y, z][axis];
                                let start = axes[axis][origin + ((a >> bit) & 1)];
                                let end = axes[axis][origin + ((b >> bit) & 1)];
                                start + t * (end - start)
                            });
                            vertices.push(point);
                            vertices.len() - 1
                        })
                    });
                    if ids[0] != ids[1] && ids[1] != ids[2] && ids[2] != ids[0] {
                        triangles.push(ids);
                    }
                }
            }
        }
    }
    Ok((vertices, triangles))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plane_interpolates_on_nonuniform_axes_and_shares_vertices() {
        let axes = [&[0., 1., 4.][..], &[-3., -1., 2.], &[10., 20., 30.]];
        let values: Vec<_> = axes[0]
            .iter()
            .flat_map(|_| axes[1].iter().flat_map(|_| axes[2].iter().copied()))
            .collect();
        for height in [15., 20.] {
            let (points, faces) = contour(axes, &values, height).unwrap();
            assert_eq!((points.len(), faces.len()), (9, 8));
            assert!(points.iter().all(|p| p[2] == height));
        }
        assert!(contour(axes, &values, 32.).unwrap().1.is_empty());
        assert!(contour(axes, &values[..3], 20.).is_err());
    }
}
