use carbonplot_core::paint::{
    polyline_dash::dash_runs_unclipped,
    polyline_outline::{polyline_outline, Cap, Join, Stroke},
};
use pyo3::prelude::*;
use std::ffi::c_void;

#[derive(Clone, Copy)]
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

enum Record {
    Move(Point),
    Line(Point),
    Cubic([Point; 3]),
    Close,
}

#[link(name = "gdi32")]
extern "system" {
    fn MoveToEx(dc: *mut c_void, x: i32, y: i32, previous: *mut Point) -> i32;
    fn LineTo(dc: *mut c_void, x: i32, y: i32) -> i32;
    fn PolyBezierTo(dc: *mut c_void, points: *const Point, count: u32) -> i32;
    fn BeginPath(dc: *mut c_void) -> i32;
    fn EndPath(dc: *mut c_void) -> i32;
    fn CloseFigure(dc: *mut c_void) -> i32;
}

fn rounded_point([a, b, c, d, e, f]: [f64; 6], x: f64, y: f64) -> Option<Point> {
    let projected_x = (a * x + c * y + e).round_ties_even();
    let projected_y = (b * x + d * y + f).round_ties_even();
    let range = f64::from(i32::MIN)..=f64::from(i32::MAX);
    if !range.contains(&projected_x) || !range.contains(&projected_y) {
        return None;
    }
    Some(Point {
        x: projected_x as i32,
        y: projected_y as i32,
    })
}

fn prepare(operations: &[(String, Vec<f64>)], matrix: [f64; 6]) -> Option<Vec<Record>> {
    let mut current = [0., 0.];
    let point = |x, y| rounded_point(matrix, x, y);
    let mut records = Vec::with_capacity(operations.len());
    for (command, coordinates) in operations {
        let record = match (command.as_str(), coordinates.as_slice()) {
            ("M", [x, y]) => Record::Move(point(*x, *y)?),
            ("L", [x, y]) => Record::Line(point(*x, *y)?),
            ("C", [x1, y1, x2, y2, x3, y3]) => {
                Record::Cubic([point(*x1, *y1)?, point(*x2, *y2)?, point(*x3, *y3)?])
            }
            ("Q", [x1, y1, x2, y2]) => {
                let [x0, y0] = current;
                Record::Cubic([
                    point(x0 + 2. * (x1 - x0) / 3., y0 + 2. * (y1 - y0) / 3.)?,
                    point(x2 + 2. * (x1 - x2) / 3., y2 + 2. * (y1 - y2) / 3.)?,
                    point(*x2, *y2)?,
                ])
            }
            ("Z", []) => Record::Close,
            _ => return None,
        };
        if let [.., x, y] = coordinates.as_slice() {
            current = [*x, *y];
        }
        records.push(record);
    }
    Some(records)
}

#[pyfunction]
pub fn _carbon_plot_record_emf_path(
    py: Python<'_>,
    dc: usize,
    operations: Vec<(String, Vec<f64>)>,
    matrix: [f64; 6],
) -> bool {
    py.detach(|| {
        let Some(records) = prepare(&operations, matrix) else {
            return false;
        };
        record_path(dc, records);
        true
    })
}

fn record_path(dc: usize, records: Vec<Record>) {
    let dc = dc as *mut c_void;
    // The caller owns the GDI recording context for the duration of this
    // call. GDI reads each fixed-size cubic array synchronously.
    for record in records {
        unsafe {
            match record {
                Record::Move(point) => MoveToEx(dc, point.x, point.y, std::ptr::null_mut()),
                Record::Line(point) => LineTo(dc, point.x, point.y),
                Record::Cubic(points) => PolyBezierTo(dc, points.as_ptr(), 3),
                Record::Close => CloseFigure(dc),
            };
        }
    }
}

#[pyfunction]
pub fn _carbon_plot_record_emf_outline(
    py: Python<'_>,
    dc: usize,
    data: &[u8],
    matrix: [f64; 6],
) -> bool {
    py.detach(|| {
        let Some(records) = prepare_outline(data, matrix) else {
            return false;
        };
        record_path(dc, records);
        true
    })
}

fn prepare_outline(data: &[u8], matrix: [f64; 6]) -> Option<Vec<Record>> {
    if data == [0, 0, 0, 0] {
        return Some(Vec::new());
    }
    let count = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
    if count == 0 || count.checked_mul(20)?.checked_add(12)? != data.len() {
        return None;
    }
    let mut elements = data[4..data.len() - 8]
        .as_chunks::<20>()
        .0
        .iter()
        .map(|chunk| {
            let value = |start| f64::from_be_bytes(chunk[start..start + 8].try_into().unwrap());
            (
                u32::from_be_bytes(chunk[..4].try_into().unwrap()),
                rounded_point(matrix, value(4), value(12)),
            )
        });
    let mut records = Vec::with_capacity(count);
    while let Some((kind, point)) = elements.next() {
        records.push(match kind {
            0 => Record::Move(point?),
            1 => Record::Line(point?),
            2 => {
                let (3, control) = elements.next()? else {
                    return None;
                };
                let (3, end) = elements.next()? else {
                    return None;
                };
                Record::Cubic([point?, control?, end?])
            }
            _ => return None,
        });
    }
    Some(records)
}

type StrokeStyle = (u8, u8, f64, f64);

fn linear_runs(data: &[u8]) -> Option<Vec<Vec<f64>>> {
    if data == [0, 0, 0, 0] {
        return Some(Vec::new());
    }
    let count = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
    if count == 0 || count.checked_mul(20)?.checked_add(12)? != data.len() {
        return None;
    }
    let mut runs: Vec<Vec<f64>> = Vec::new();
    for chunk in data[4..data.len() - 8].as_chunks::<20>().0 {
        let kind = u32::from_be_bytes(chunk[..4].try_into().ok()?);
        match kind {
            0 => runs.push(Vec::new()),
            1 => {}
            _ => return None,
        }
        let x = f64::from_be_bytes(chunk[4..12].try_into().ok()?);
        let y = f64::from_be_bytes(chunk[12..20].try_into().ok()?);
        runs.last_mut()?.extend([x, y]);
    }
    Some(runs)
}

fn dashed_outline(
    data: &[u8],
    matrix: [f64; 6],
    style: StrokeStyle,
    pattern: &[f64],
    phase: f64,
) -> Option<Vec<Record>> {
    let (cap, join, width, miter_limit) = style;
    let cap = match cap {
        0 => Cap::Flat,
        1 => Cap::Square,
        2 => Cap::Round,
        _ => return None,
    };
    let join = match join {
        0 => Join::Bevel,
        1 => Join::Round,
        2 => Join::Miter,
        3 => Join::SvgMiter,
        _ => return None,
    };
    let stroke = Stroke {
        cap,
        join,
        width,
        miter_limit,
    };
    let runs = linear_runs(data)?;
    let runs: Vec<_> = runs.iter().map(Vec::as_slice).collect();
    let dashes = dash_runs_unclipped(&runs, stroke, pattern, phase)?;
    let outline = polyline_outline(dashes.iter().map(Vec::as_slice), stroke, false)?;
    let mut elements = outline.into_iter();
    let point = |[x, y]: [f64; 2]| rounded_point(matrix, x, y);
    let mut records = Vec::with_capacity(elements.len());
    while let Some((kind, coordinate)) = elements.next() {
        let first = point(coordinate)?;
        records.push(match kind {
            0 => Record::Move(first),
            1 => Record::Line(first),
            2 => {
                let (3, control) = elements.next()? else {
                    return None;
                };
                let (3, end) = elements.next()? else {
                    return None;
                };
                Record::Cubic([first, point(control)?, point(end)?])
            }
            _ => return None,
        });
    }
    Some(records)
}

/// Returns 0 when the input needs the reference path, 1 for an empty
/// stroke, or 2 when the closed GDI path is ready to fill.
#[pyfunction]
pub fn _carbon_plot_record_emf_dashed_outline(
    py: Python<'_>,
    dc: usize,
    data: &[u8],
    matrix: [f64; 6],
    style: StrokeStyle,
    pattern: Vec<f64>,
    phase: f64,
) -> u8 {
    py.detach(|| {
        let Some(records) = dashed_outline(data, matrix, style, &pattern, phase) else {
            return 0;
        };
        if records.is_empty() {
            return 1;
        }
        let handle = dc as *mut c_void;
        if handle.is_null() || unsafe { BeginPath(handle) } == 0 {
            return 1;
        }
        record_path(dc, records);
        if unsafe { EndPath(handle) } == 0 {
            1
        } else {
            2
        }
    })
}
