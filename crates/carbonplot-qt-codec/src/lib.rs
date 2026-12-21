#![forbid(unsafe_code)]
#![allow(clippy::type_complexity, clippy::manual_is_multiple_of)]
use carbonplot_core::paint::{
    clipped_points, mapped, path_elements, PathTileIndex, MIN_TILE_POINTS,
};
use serde_json::Value;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:82-183
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
/// Expand a Qt-recorded single marker into a flat, ordered vector command
/// stream. Unknown Qt formats fall back; no raster atlas or point reduction.
pub fn marker_picture(template: &[u8], points: &[f64], shape: &str) -> Option<Vec<u8>> {
    if template.len() < 68
        || &template[..4] != b"QPIC"
        || template[6..10] != [0, 23, 0, 0]
        || template[10..12] != [30, 4]
        || template[template.len() - 2..] != [31, 0]
        || points.len() % 2 != 0
        || points.len() > 20_000_000
    {
        return None;
    }
    let mut geometry = 32;
    loop {
        let size = *template.get(geometry + 1)? as usize;
        if size == 255 {
            return None;
        }
        let next = geometry.checked_add(size + 2)?;
        if next == template.len() - 2 {
            break;
        }
        if next > template.len() - 2 {
            return None;
        }
        geometry = next;
    }
    let command = template[geometry];
    let payload = &template[geometry + 2..template.len() - 2];
    let f64_at = |offset: usize| -> Option<f64> {
        Some(f64::from_be_bytes(
            payload.get(offset..offset + 8)?.try_into().ok()?,
        ))
    };
    let (opcode, offsets, tail) = match (shape, command, payload.len()) {
        ("circle", 7, 32) => (
            7,
            vec![[f64_at(0)?, f64_at(8)?], [f64_at(16)?, f64_at(24)?]],
            Vec::new(),
        ),
        ("square", 25, 112) => {
            if u32::from_be_bytes(payload[..4].try_into().ok()?) != 5 {
                return None;
            }
            let vertices: Vec<[f64; 2]> = (0..5)
                .map(|i| Some([f64_at(8 + i * 20)?, f64_at(16 + i * 20)?]))
                .collect::<Option<_>>()?;
            for i in 0..5 {
                let kind = u32::from_be_bytes(payload[4 + i * 20..8 + i * 20].try_into().ok()?);
                if kind != if i == 0 { 0 } else { 1 } {
                    return None;
                }
            }
            if vertices[0] != vertices[4]
                || vertices[0][1] != vertices[1][1]
                || vertices[1][0] != vertices[2][0]
                || vertices[2][1] != vertices[3][1]
                || vertices[3][0] != vertices[0][0]
            {
                return None;
            }
            // Replay the original rectangle primitive, not Qt's recorded path.
            (
                5,
                vec![
                    vertices[0],
                    [
                        vertices[1][0] - vertices[0][0],
                        vertices[2][1] - vertices[0][1],
                    ],
                ],
                Vec::new(),
            )
        }
        ("diamond" | "triangle", 13, 53 | 69) => {
            let count = u32::from_be_bytes(payload[..4].try_into().ok()?) as usize;
            if count != if shape == "triangle" { 3 } else { 4 } || payload.len() != 5 + 16 * count {
                return None;
            }
            let vertices = (0..count)
                .map(|i| Some([f64_at(4 + 16 * i)?, f64_at(12 + 16 * i)?]))
                .collect::<Option<Vec<_>>>()?;
            (13, vertices, vec![*payload.last()?])
        }
        _ => return None,
    };
    let count = u32::from_be_bytes(template[28..32].try_into().ok()?);
    let n = points.len() / 2;
    if n == 0 {
        return None;
    }
    let payload_size = if opcode == 13 {
        5 + offsets.len() * 16
    } else {
        32
    };
    if n.checked_mul(payload_size + 2)? > 512_000_000 {
        return None;
    }
    let mut out = Vec::with_capacity(geometry + n * (payload_size + 2) + 2);
    out.extend_from_slice(&template[..geometry]);
    out[28..32].copy_from_slice(&count.checked_add(n as u32 - 1)?.to_be_bytes());
    out[12..28].copy_from_slice(
        &[
            (-1_000_000_i32).to_be_bytes(),
            (-1_000_000_i32).to_be_bytes(),
            2_000_000_i32.to_be_bytes(),
            2_000_000_i32.to_be_bytes(),
        ]
        .concat(),
    );
    for p in points.as_chunks::<2>().0 {
        out.extend_from_slice(&[opcode, payload_size as u8]);
        if opcode == 13 {
            out.extend_from_slice(&(offsets.len() as u32).to_be_bytes());
        }
        for (index, vertex) in offsets.iter().enumerate() {
            let translate = opcode == 13 || index == 0;
            for (axis, value) in vertex.iter().enumerate() {
                out.extend_from_slice(
                    &(value + if translate { p[axis] } else { 0. }).to_be_bytes(),
                );
            }
        }
        out.extend_from_slice(&tail);
    }
    out.extend_from_slice(&[31, 0]);
    let mut table = [0_u16; 256];
    for (i, entry) in table.iter_mut().enumerate() {
        let mut value = i as u16;
        for _ in 0..8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ 0x8408
            } else {
                value >> 1
            };
        }
        *entry = value;
    }
    let mut crc = 0xffff_u16;
    for byte in &out[6..] {
        crc = (crc >> 8) ^ table[((crc ^ *byte as u16) & 255) as usize];
    }
    out[4..6].copy_from_slice(&(!crc).to_be_bytes());
    Some(out)
}
/// Disjoint physical-pixel tiles bound Qt's stroke rasterizer complexity.
/// Every tile retains all original vertices plus a conservative join halo.
pub fn tiles(
    points: &[Option<[f64; 2]>],
    d: [f64; 4],
    r: [f64; 4],
    dpr: f64,
    margin: f64,
) -> Option<Vec<(f64, f64, Vec<u8>)>> {
    if !tileable(points.len(), dpr, margin) {
        return None;
    }
    let finite: Vec<(usize, f64)> = points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.map(|p| (i, mapped(p[0], p[1], d, r)[0])))
        .collect();
    if finite.is_empty() || finite.windows(2).any(|p| p[0].1 > p[1].1) {
        return None;
    }
    encode_tiles(d, r, dpr, margin, |left, right| {
        let begin = finite.partition_point(|p| p.1 < left).saturating_sub(1);
        let end = (finite.partition_point(|p| p.1 <= right) + 1).min(finite.len());
        (begin < end).then(|| &points[finite[begin].0..=finite[end - 1].0])
    })
}

pub fn indexed_tiles(
    points: &[Option<[f64; 2]>],
    index: Option<&PathTileIndex>,
    d: [f64; 4],
    r: [f64; 4],
    dpr: f64,
    margin: f64,
) -> Option<Vec<(f64, f64, Vec<u8>)>> {
    if !tileable(points.len(), dpr, margin) {
        return None;
    }
    let Some(index) = index else {
        return tiles(points, d, r, dpr, margin);
    };
    let mapped_x = |ordinal| {
        let [x, y] = points[index.source_row(ordinal)].unwrap();
        mapped(x, y, d, r)[0]
    };
    let len = index.source_count();
    // For a positive X projection, finite projected endpoints bound all other
    // values. Compare with the original forward projection at search probes
    // to keep exactly the same tile boundaries at rounded screen coordinates.
    if r[2] < 0. || !mapped_x(0).is_finite() || !mapped_x(len - 1).is_finite() {
        return tiles(points, d, r, dpr, margin);
    }
    encode_tiles(d, r, dpr, margin, |left, right| {
        let begin = partition_point(len, |ordinal| mapped_x(ordinal) < left).saturating_sub(1);
        let end = (partition_point(len, |ordinal| mapped_x(ordinal) <= right) + 1).min(len);
        (begin < end).then(|| &points[index.source_row(begin)..=index.source_row(end - 1)])
    })
}

fn tileable(len: usize, dpr: f64, margin: f64) -> bool {
    len >= MIN_TILE_POINTS && dpr.is_finite() && dpr > 0. && margin.is_finite() && margin >= 0.
}

fn partition_point(len: usize, mut before: impl FnMut(usize) -> bool) -> usize {
    let (mut start, mut end) = (0, len);
    while start < end {
        let mid = start + (end - start) / 2;
        if before(mid) {
            start = mid + 1;
        } else {
            end = mid;
        }
    }
    start
}

fn encode_tiles<'a>(
    d: [f64; 4],
    r: [f64; 4],
    dpr: f64,
    margin: f64,
    slice: impl Fn(f64, f64) -> Option<&'a [Option<[f64; 2]>]>,
) -> Option<Vec<(f64, f64, Vec<u8>)>> {
    let first = (((r[0] - margin) * dpr / 64.).floor() * 64.) as i64;
    let last = ((r[0] + r[2] + margin) * dpr).ceil() as i64;
    if last.checked_sub(first)? > 32_768 {
        return None;
    }
    let mut result = Vec::new();
    for pixel in (first..last).step_by(64) {
        let left = pixel as f64 / dpr;
        let right = pixel.checked_add(64)? as f64 / dpr;
        if let Some(points) = slice(left - margin, right + margin) {
            result.push((left, right, typed_path(points, d, r)));
        }
    }
    Some(result)
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:190-204
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
pub fn path(points: &Value, d: [f64; 4], r: [f64; 4]) -> Vec<u8> {
    encode_path(
        points.as_array().into_iter().flatten().map(|point| {
            point[0]
                .as_f64()
                .zip(point[1].as_f64())
                .map(|(x, y)| [x, y])
        }),
        d,
        r,
    )
}
pub fn typed_path(points: &[Option<[f64; 2]>], d: [f64; 4], r: [f64; 4]) -> Vec<u8> {
    encode_path(points.iter().copied(), d, r)
}
/// Encode the core's complete clipped point sequence without changing vertices.
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:205-279
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
pub fn clipped_typed_path(
    points: &[Option<[f64; 2]>],
    d: [f64; 4],
    r: [f64; 4],
    margin: f64,
) -> Vec<u8> {
    typed_path(&clipped_points(points, d, r, margin), d, r)
}
/// Map core points, retaining Qt duplicate/move semantics in core path_elements.
pub fn encode_path(
    points: impl Iterator<Item = Option<[f64; 2]>>,
    d: [f64; 4],
    r: [f64; 4],
) -> Vec<u8> {
    let (elements, last_move) = path_elements(points, d, r);
    encode_elements(&elements, last_move)
}
/// Serialize neutral core elements and last move index as QDataStream bytes.
pub fn encode_elements(elements: &[(i32, [f64; 2])], last_move: usize) -> Vec<u8> {
    encode_path_elements(elements.len(), elements.iter().copied(), last_move)
}

pub fn encode_linear_contour(points: &[[f64; 2]]) -> Vec<u8> {
    let elements = points
        .iter()
        .enumerate()
        .map(|(i, &point)| (i32::from(i != 0), point));
    encode_path_elements(points.len(), elements, 0)
}

fn encode_path_elements(
    count: usize,
    elements: impl Iterator<Item = (i32, [f64; 2])>,
    last_move: usize,
) -> Vec<u8> {
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:280-292
    // Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
    let mut bytes = Vec::with_capacity(12 + 20 * count);
    bytes.extend_from_slice(&(count as i32).to_be_bytes());
    for (kind, [x, y]) in elements {
        bytes.extend_from_slice(&kind.to_be_bytes());
        bytes.extend_from_slice(&x.to_be_bytes());
        bytes.extend_from_slice(&y.to_be_bytes());
    }
    if count != 0 {
        bytes.extend_from_slice(&(last_move as i32).to_be_bytes());
        bytes.extend_from_slice(&0_i32.to_be_bytes());
    }
    bytes
}

/// Extract only MoveTo/LineTo paths. Each returned vector stores interleaved X/Y.
pub fn decode_linear_runs(data: &[u8]) -> Option<Vec<Vec<f64>>> {
    decode_runs(data, false)
}

/// Limit the bulk QPolygonF replay to finite odd-even paths with valid move metadata.
pub fn decode_qt_replay_runs(data: &[u8]) -> Option<Vec<Vec<f64>>> {
    decode_runs(data, true)
}

fn decode_runs(data: &[u8], qt_replay: bool) -> Option<Vec<Vec<f64>>> {
    let count = usize::try_from(i32::from_be_bytes(data.get(..4)?.try_into().ok()?)).ok()?;
    if count < 2 || count.checked_mul(20)?.checked_add(12)? != data.len() {
        return None;
    }
    let last_move = if qt_replay {
        if count < 4096 || data[data.len() - 4..] != [0; 4] {
            return None;
        }
        Some(u32::from_be_bytes(data[data.len() - 8..data.len() - 4].try_into().ok()?) as usize)
    } else {
        None
    };
    let mut runs = Vec::<Vec<f64>>::new();
    let mut observed_move = 0;
    for (index, element) in data[4..data.len() - 8]
        .as_chunks::<20>()
        .0
        .iter()
        .enumerate()
    {
        match element[..4] {
            [0, 0, 0, 0] => {
                if qt_replay && runs.len() == 64 {
                    return None;
                }
                observed_move = index;
                runs.push(Vec::new());
            }
            [0, 0, 0, 1] => {}
            _ => return None,
        }
        let run = runs.last_mut()?;
        for value in element[4..].as_chunks::<8>().0 {
            let value = f64::from_be_bytes(*value);
            if qt_replay && !(value.is_finite() && value.abs() <= 1e100) {
                return None;
            }
            run.push(value);
        }
    }
    if last_move.is_some_and(|expected| expected != observed_move) {
        return None;
    }
    Some(runs)
}

#[cfg(test)]
mod replay_tests {
    use super::{decode_linear_runs, decode_qt_replay_runs, encode_elements};

    #[test]
    fn qt_replay_requires_valid_move_metadata_and_odd_even_fill() {
        let elements: Vec<_> = (0..4096)
            .map(|index| (i32::from(index != 0 && index != 2048), [index as f64, 0.]))
            .collect();
        let mut encoded = encode_elements(&elements, 2048);
        assert_eq!(decode_qt_replay_runs(&encoded).unwrap().len(), 2);
        *encoded.last_mut().unwrap() = 1;
        assert!(decode_qt_replay_runs(&encoded).is_none());
        assert!(decode_linear_runs(&encoded).is_some());
        assert!(decode_qt_replay_runs(&encode_elements(&elements, 0)).is_none());
        assert!(decode_qt_replay_runs(&encode_elements(&elements[..4095], 2048)).is_none());
    }
}
