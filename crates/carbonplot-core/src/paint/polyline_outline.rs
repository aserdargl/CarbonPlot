//! Solid polyline outlines with Qt-compatible caps and joins.
//!
//! Geometry is constructed in logical pixels, before the device transform
//! and quantization. The quarter-circle cubic convention matches Qt 6.10.

use std::f64::consts::PI;

type Point = [f64; 2];
type Element = (u8, Point);
type Cubic = [Point; 4];
const KAPPA: f64 = 0.5522847498;

fn add([x, y]: Point, [dx, dy]: Point) -> Point {
    [x + dx, y + dy]
}

fn sub([x, y]: Point, [dx, dy]: Point) -> Point {
    [x - dx, y - dy]
}

fn relative_eq(a: f64, b: f64) -> bool {
    (a - b).abs() * 1e12 <= a.abs().min(b.abs())
}

pub(super) fn point_eq(a: Point, b: Point) -> bool {
    a.into_iter().zip(b).all(|(x, y)| {
        if x == 0. || y == 0. {
            (x - y).abs() <= 1e-12
        } else {
            relative_eq(x, y)
        }
    })
}

#[derive(Clone, Copy, Default)]
struct Line {
    start: Point,
    end: Point,
}

impl Line {
    fn delta(self) -> Point {
        sub(self.end, self.start)
    }

    fn length(self) -> f64 {
        let [dx, dy] = self.delta();
        dx.hypot(dy)
    }

    fn shifted(self, by: Point) -> Self {
        Self {
            start: add(self.start, by),
            end: add(self.end, by),
        }
    }

    fn reversed(self) -> Self {
        Self {
            start: self.end,
            end: self.start,
        }
    }

    fn resized(self, length: f64) -> Self {
        let old = self.length();
        if old == 0. {
            return self;
        }
        Self {
            start: self.start,
            end: add(self.start, self.delta().map(|v| length * (v / old))),
        }
    }

    fn angle(self) -> f64 {
        let [dx, dy] = self.delta();
        let angle = (-dy).atan2(dx) * (180. / PI);
        let angle = if angle < 0. { angle + 360. } else { angle };
        if relative_eq(angle, 360.) {
            0.
        } else {
            angle
        }
    }

    fn angle_to(self, other: Self) -> f64 {
        if point_eq(self.start, self.end) || point_eq(other.start, other.end) {
            return 0.;
        }
        let delta = other.angle() - self.angle();
        if relative_eq(delta, 360.) {
            0.
        } else if delta < 0. {
            delta + 360.
        } else {
            delta
        }
    }

    fn intersection(self, other: Self) -> (bool, Option<Point>) {
        let [ax, ay] = self.delta();
        let [bx, by] = other.reversed().delta();
        let [cx, cy] = sub(self.start, other.start);
        let det = ay * bx - ax * by;
        if det == 0. || !det.is_finite() {
            return (false, None);
        }
        let inv = 1. / det;
        let t = (by * cx - bx * cy) * inv;
        let u = (ax * cy - ay * cx) * inv;
        (
            (0. ..=1.).contains(&t) && (0. ..=1.).contains(&u),
            Some(add(self.start, [t * ax, t * ay])),
        )
    }
}

#[derive(Clone, Copy)]
pub enum Cap {
    Flat,
    Square,
    Round,
}

#[derive(Clone, Copy)]
pub enum Join {
    Bevel,
    Round,
    Miter,
    SvgMiter,
}

#[derive(Clone, Copy)]
pub struct Stroke {
    pub cap: Cap,
    pub join: Join,
    pub width: f64,
    pub miter_limit: f64,
}

struct Outline {
    elements: Vec<Element>,
    tangent: Line,
    stroke: Stroke,
}

impl Outline {
    fn line_to(&mut self, kind: u8, to: Point) {
        self.tangent = Line {
            start: self.tangent.end,
            end: to,
        };
        if kind == 0 || !self.elements.last().is_some_and(|&(_, p)| point_eq(p, to)) {
            self.elements.push((kind, to));
        }
    }

    fn curve_to(&mut self, [a, b, end]: [Point; 3]) {
        let last = self.tangent.end;
        let start = if b != end {
            b
        } else if a != end {
            a
        } else {
            last
        };
        self.tangent = Line { start, end };
        if !self
            .elements
            .last()
            .is_some_and(|&(_, p)| point_eq(p, a) && point_eq(a, b) && point_eq(b, end))
        {
            self.elements.extend([(2, a), (3, b), (3, end)]);
        }
    }

    fn connected(&self, next: Line) -> bool {
        self.tangent
            .end
            .into_iter()
            .zip(next.start)
            .all(|(a, b)| relative_eq(a, b))
    }

    fn join(&mut self, center: Point, next: Line) {
        if self.connected(next) {
            return;
        }
        let previous = self.tangent;
        let bridge = Line {
            start: previous.end,
            end: next.start,
        };
        let angle = bridge.angle_to(previous);
        let (bounded, intersection) = previous.intersection(next);
        if !matches!(self.stroke.join, Join::Round) {
            if bounded || (angle > 90. && !relative_eq(angle, 90.)) {
                self.line_to(1, center);
            } else {
                let limit = self.stroke.width * self.stroke.miter_limit;
                match self.stroke.join {
                    Join::Miter => {
                        if let Some(point) = intersection.filter(|p| {
                            let [dx, dy] = sub(*p, previous.end);
                            dx.hypot(dy) <= limit
                        }) {
                            self.line_to(1, point);
                        } else {
                            self.line_to(1, previous.resized(limit).shifted(previous.delta()).end);
                            let side = next.resized(limit);
                            self.line_to(1, side.shifted(side.delta().map(|v| -v)).start);
                        }
                    }
                    Join::SvgMiter => {
                        if let Some(point) = intersection.filter(|p| {
                            let [dx, dy] = sub(*p, center);
                            dx.hypot(dy) <= limit / 2.
                        }) {
                            self.line_to(1, point);
                        }
                    }
                    _ => {}
                }
            }
        } else if (bounded || angle > 90.01) && next.length() > self.stroke.width / 2. {
            self.line_to(1, center);
        } else {
            let a = if point_eq(previous.start, previous.end) {
                0.
            } else {
                previous.angle()
            };
            let b = if point_eq(next.start, next.end) {
                0.
            } else {
                next.angle()
            };
            clockwise_arc(
                center,
                self.stroke.width / 2.,
                a + 90.,
                (b - a).abs(),
                |points| self.curve_to(points),
            );
        }
        self.line_to(1, next.start);
    }

    fn cap(&mut self, center: Point, next: Line) {
        if self.connected(next) {
            return;
        }
        let prev = self.tangent;
        let radius = self.stroke.width / 2.;
        if matches!(self.stroke.cap, Cap::Flat) {
            let bridge = Line {
                start: prev.end,
                end: next.start,
            };
            let angle = bridge.angle_to(prev);
            if prev.intersection(next).0 || (angle > 90. && !relative_eq(angle, 90.)) {
                self.line_to(1, center);
            }
            self.line_to(1, next.start);
            return;
        }
        let round = matches!(self.stroke.cap, Cap::Round);
        let [dx, dy] = prev.delta();
        let [nx, ny] = next.delta();
        let longitudinal = if dx * nx + dy * ny > 0. {
            prev.reversed()
        } else {
            prev.shifted([dx, dy])
        }
        .resized(if round { KAPPA * radius } else { radius });
        if !round {
            let reverse = next.reversed();
            let extended = reverse.shifted(reverse.delta()).resized(radius);
            self.line_to(1, longitudinal.end);
            self.line_to(1, extended.end);
            self.line_to(1, extended.start);
            return;
        }
        let [rx, ry] = sub(prev.end, center);
        let transverse = Line {
            start: center,
            end: prev.end,
        }
        .shifted([-ry, rx])
        .resized(KAPPA * radius);
        self.curve_to([longitudinal.end, transverse.end, transverse.start]);
        let far_control = add(transverse.start, sub(transverse.start, transverse.end));
        let far = longitudinal.shifted(sub(next.start, longitudinal.start));
        self.curve_to([far_control, far.end, far.start]);
    }

    fn side(
        &mut self,
        points: impl Iterator<Item = Point>,
        cap: bool,
        force_open: bool,
    ) -> Option<(Line, Point, bool)> {
        let mut points = points;
        let mut previous = points.next()?;
        let start = previous;
        let mut first = None;
        for point in points {
            if point_eq(previous, point) {
                continue;
            }
            let edge = Line {
                start: previous,
                end: point,
            };
            let [dx, dy] = edge.delta();
            let normal = Line {
                start: previous,
                end: add(previous, [dy, -dx]),
            };
            let shifted = edge.shifted(normal.resized(self.stroke.width / 2.).delta());
            if first.is_some() {
                self.join(previous, shifted);
            } else {
                if cap {
                    self.cap(previous, shifted);
                } else {
                    self.line_to(0, shifted.start);
                }
                first = Some(shifted);
            }
            self.line_to(1, shifted.end);
            previous = point;
        }
        let first = first?;
        let closed = !force_open
            && start
                .into_iter()
                .zip(previous)
                .all(|(a, b)| relative_eq(a, b));
        if closed {
            self.join(previous, first);
        }
        Some((first, start, closed))
    }
}

fn quarter_parameter(degrees: f64) -> f64 {
    if degrees.abs() <= 1e-12 {
        return 0.;
    }
    if relative_eq(degrees, 90.) {
        return 1.;
    }
    let radians = degrees * (PI / 180.);
    let target_x = radians.cos();
    let target_y = radians.sin();
    let ax = 2. - 3. * KAPPA;
    let bx = 3. * (KAPPA - 1.);
    let mut x = degrees / 90.;
    for _ in 0..2 {
        x -= (((ax * x + bx) * x) * x + 1. - target_x)
            / (((6. - 9. * KAPPA) * x + 6. * (KAPPA - 1.)) * x);
    }
    let ay = 3. * KAPPA - 2.;
    let mut y = x;
    for _ in 0..2 {
        y -= (((ay * y - 6. * KAPPA + 3.) * y + 3. * KAPPA) * y - target_y)
            / (((9. * KAPPA - 6.) * y + 12. * KAPPA - 6.) * y + 3. * KAPPA);
    }
    0.5 * (x + y)
}

fn split([a, b, c, d]: Cubic, t: f64) -> (Cubic, Cubic) {
    let mix = |a: Point, b: Point| add(a, sub(b, a).map(|v| t * v));
    let ab = mix(a, b);
    let bc = mix(b, c);
    let cd = mix(c, d);
    let abc = mix(ab, bc);
    let bcd = mix(bc, cd);
    let mid = mix(abc, bcd);
    ([a, ab, abc, mid], [mid, bcd, cd, d])
}

fn ellipse_point(center: Point, radius: f64, degrees: f64) -> Point {
    let quadrant_fraction = (degrees - 360. * (degrees / 360.).floor()) / 90.;
    let quadrant = quadrant_fraction as i32;
    let t = quarter_parameter(90. * (quadrant_fraction - f64::from(quadrant)));
    let t = if quadrant & 1 != 0 { 1. - t } else { t };
    let remaining = 1. - t;
    let b = remaining * remaining;
    let c = t * t;
    let d = c * t;
    let a = b * remaining;
    let b = b * (3. * t);
    let c = c * (3. * remaining);
    let x = (a + b + c * KAPPA) * radius;
    let y = (d + c + b * KAPPA) * radius;
    add(
        center,
        [
            if quadrant == 1 || quadrant == 2 {
                -x
            } else {
                x
            },
            if quadrant == 0 || quadrant == 1 {
                -y
            } else {
                y
            },
        ],
    )
}

fn clockwise_arc(
    center: Point,
    radius: f64,
    start: f64,
    sweep: f64,
    mut emit: impl FnMut([Point; 3]),
) {
    let end = start - sweep.min(360.);
    let mut first_sector = (start / 90.).floor() as i32;
    let mut last_sector = (end / 90.).floor() as i32;
    let mut first = 1. - (start - f64::from(first_sector) * 90.) / 90.;
    let mut last = 1. - (end - f64::from(last_sector) * 90.) / 90.;
    if (first - 1.).abs() <= 1e-12 {
        first = 0.;
        first_sector -= 1;
    }
    if last.abs() <= 1e-12 {
        last = 1.;
        last_sector += 1;
    }
    let first = quarter_parameter(first * 90.);
    let last = quarter_parameter(last * 90.);
    if first_sector == last_sector && relative_eq(first, last) {
        return;
    }
    let [x, y] = sub(center, [radius, radius]);
    let x_mid = x + radius;
    let y_mid = y + radius;
    let quadrant_points = [
        [x + 2. * radius, y_mid],
        [x + 2. * radius, y_mid + KAPPA * radius],
        [x_mid + KAPPA * radius, y + 2. * radius],
        [x_mid, y + 2. * radius],
        [x_mid - KAPPA * radius, y + 2. * radius],
        [x, y_mid + KAPPA * radius],
        [x, y_mid],
        [x, y_mid - KAPPA * radius],
        [x_mid - KAPPA * radius, y],
        [x_mid, y],
        [x_mid + KAPPA * radius, y],
        [x + 2. * radius, y_mid - KAPPA * radius],
        [x + 2. * radius, y_mid],
    ];
    for sector in (last_sector..=first_sector).rev() {
        let base = (3 - sector.rem_euclid(4)) as usize * 3;
        let mut part = [
            quadrant_points[base],
            quadrant_points[base + 1],
            quadrant_points[base + 2],
            quadrant_points[base + 3],
        ];
        let from = if sector == first_sector && first.abs() > 1e-12 {
            first
        } else {
            0.
        };
        let to = if sector == last_sector && (last - 1.).abs() > 1e-12 {
            last
        } else {
            1.
        };
        if from != 0. || to != 1. {
            part = split(split(part, from).1, (to - from) / (1. - from)).0;
        }
        if sector == last_sector {
            part[3] = ellipse_point(add([x, y], [radius, radius]), radius, end);
        }
        emit([part[1], part[2], part[3]]);
    }
}

pub fn polyline_outline<'a>(
    runs: impl IntoIterator<Item = &'a [f64]>,
    stroke: Stroke,
    force_open: bool,
) -> Option<Vec<Element>> {
    if !(stroke.width.is_finite() && stroke.width > 0. && stroke.miter_limit.is_finite()) {
        return None;
    }
    let mut outline = Outline {
        stroke,
        elements: Vec::new(),
        tangent: Line::default(),
    };
    for run in runs {
        if run.len() == 2 {
            continue;
        }
        if run.len() < 4 || run.len() % 2 != 0 || !run.iter().all(|v| v.is_finite()) {
            return None;
        }
        let points = run.as_chunks::<2>().0.iter().map(|p| [p[0], p[1]]);
        let Some((tangent, start, closed)) = outline.side(points.clone(), false, force_open) else {
            continue;
        };
        let (_, _, reverse_closed) = outline.side(points.rev(), !closed, force_open)?;
        if !reverse_closed {
            outline.cap(start, tangent);
        }
    }
    Some(outline.elements)
}
