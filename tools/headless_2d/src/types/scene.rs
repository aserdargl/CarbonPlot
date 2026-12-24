//! Three-dimensional charts drawn as sorted polygons, also in vector files.
use super::{same_length, Built, Plot, Style};
use crate::layer::{with_alpha, ColorScale, Label, Layer, Mark, Pen, Polygon, Rgba};
use carbonplot_core::{
    axes::{nice_ticks_with_step, tick_labels},
    isosurface,
};

/// View direction in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Turn around the vertical axis.
    pub azimuth: f64,
    /// Height above the horizon, from −90 to 90.
    pub elevation: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            azimuth: -55.,
            elevation: 28.,
        }
    }
}

/// Something drawn at a depth.
enum Item {
    Face {
        corners: Vec<[f64; 3]>,
        color: Rgba,
        edge: Option<Pen>,
        shaded: bool,
        /// Position whose depth sorts the face, and the order at equal depth.
        anchor: Option<([f64; 3], usize)>,
    },
    Line([[f64; 3]; 2], Pen),
    Point([f64; 3], Rgba, f32),
}

/// Shapes of a sorted scene.
enum Shape {
    Face(Polygon),
    Line([[f64; 2]; 2], Pen),
    Point([f64; 2], Rgba, f32),
}

/// Three-dimensional content on shared axes. Add content, then call
/// [`Scene::build`].
pub struct Scene {
    camera: Camera,
    ranges: [[f64; 2]; 3],
    items: Vec<Item>,
    scale: Option<ColorScale>,
    names: [String; 3],
    /// Names at 0, 1, 2 and so on along X and Y.
    categories: [Option<Vec<String>>; 2],
    legend: Vec<Layer<'static>>,
}

/// Half lengths of the box along X, Y and Z.
const BOX: [f64; 3] = [1., 1., 0.72];

fn whole(points: &[[f64; 3]]) -> bool {
    points.iter().flatten().all(|v| v.is_finite())
}

impl Scene {
    pub fn new(camera: Camera, names: [String; 3]) -> Result<Self, String> {
        if !camera.azimuth.is_finite() || !(-90. ..=90.).contains(&camera.elevation) {
            return Err("Expected an elevation from -90 to 90 degrees".into());
        }
        Ok(Self {
            camera,
            ranges: [[f64::INFINITY, f64::NEG_INFINITY]; 3],
            items: Vec::new(),
            scale: None,
            names,
            categories: [None, None],
            legend: Vec::new(),
        })
    }

    /// Widen the axes to cover `points`.
    pub fn include(&mut self, points: impl IntoIterator<Item = [f64; 3]>) {
        for p in points {
            if p.iter().all(|v| v.is_finite()) {
                for (range, v) in self.ranges.iter_mut().zip(p) {
                    *range = [range[0].min(v), range[1].max(v)];
                }
            }
        }
    }

    fn close_ranges(&mut self) -> Result<(), String> {
        if !self.ranges.iter().all(|[a, b]| (b - a).is_finite()) {
            return Err("Expected at least one finite point".into());
        }
        for range in &mut self.ranges {
            if range[0] == range[1] {
                let room = range[0].abs().max(1.) * 0.05;
                *range = [range[0] - room, range[1] + room];
            }
        }
        Ok(())
    }

    /// Position in the box from −1 to 1 along each axis.
    fn unit(&self, p: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| {
            let [low, high] = self.ranges[i];
            (2. * (p[i] - low) / (high - low) - 1.) * BOX[i]
        })
    }

    /// Screen position and depth of a position in the box.
    fn turn(&self, [x, y, z]: [f64; 3]) -> ([f64; 2], f64) {
        let (sa, ca) = self.camera.azimuth.to_radians().sin_cos();
        let (se, ce) = self.camera.elevation.to_radians().sin_cos();
        // The camera is at the azimuth and looks at the center.
        let right = -x * sa + y * ca;
        let toward = x * ca + y * sa;
        let up = z * ce - toward * se;
        let depth = toward * ce + z * se;
        let near = 6. / (6. - depth);
        ([right * near, up * near], depth)
    }

    fn project(&self, p: [f64; 3]) -> ([f64; 2], f64) {
        self.turn(self.unit(p))
    }

    /// One colored face. Light from the upper left of the camera shades it.
    fn shape(&self, item: &Item) -> (f64, Shape) {
        match item {
            Item::Line([a, b], pen) => {
                let [(a, da), (b, db)] = [self.project(*a), self.project(*b)];
                ((da + db) / 2. + 1e-3, Shape::Line([a, b], pen.clone()))
            }
            Item::Point(p, color, diameter) => {
                let (at, depth) = self.project(*p);
                (depth + 2e-3, Shape::Point(at, *color, *diameter))
            }
            Item::Face {
                corners,
                color,
                edge,
                shaded,
                anchor,
            } => {
                let units: Vec<_> = corners.iter().map(|p| self.unit(*p)).collect();
                let color = if *shaded {
                    self.shade(&units, *color)
                } else {
                    *color
                };
                let turned: Vec<_> = units.iter().map(|p| self.turn(*p)).collect();
                let depth = match anchor {
                    Some((at, order)) => self.project(*at).1 + *order as f64 * 1e-6,
                    None => turned.iter().map(|t| t.1).sum::<f64>() / turned.len() as f64,
                };
                let ring = turned.into_iter().map(|t| t.0).collect();
                let polygon = match edge {
                    Some(pen) => Polygon::filled(ring, color).outlined(pen.clone()),
                    None if color[3] == 255 => Polygon::seamless(ring, color),
                    None => Polygon::filled(ring, color),
                };
                (depth, Shape::Face(polygon))
            }
        }
    }

    fn shade(&self, units: &[[f64; 3]], [r, g, b, a]: Rgba) -> Rgba {
        let [p, q, s] = [units[0], units[1], units[units.len() - 1]];
        let u: [f64; 3] = std::array::from_fn(|i| q[i] - p[i]);
        let v: [f64; 3] = std::array::from_fn(|i| s[i] - p[i]);
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
        if length == 0. {
            return [r, g, b, a];
        }
        let angle = (self.camera.azimuth - 35.).to_radians();
        let light = [0.55 * angle.cos(), 0.55 * angle.sin(), 0.835];
        let facing: f64 = normal.iter().zip(light).map(|(n, l)| n * l).sum();
        let bright = 0.68 + 0.32 * (facing / length).abs();
        let [r, g, b] = [r, g, b].map(|v| (f64::from(v) * bright).round() as u8);
        [r, g, b, a]
    }

    fn face(&mut self, corners: &[[f64; 3]], color: Rgba, edge: Option<Pen>) {
        if whole(corners) {
            self.items.push(Item::Face {
                corners: corners.to_vec(),
                color,
                edge,
                shaded: true,
                anchor: None,
            });
        }
    }

    /// Legend entry with the swatch of `mark`.
    fn entry(&mut self, name: &str, mark: Mark<'static>) {
        if !name.is_empty() {
            self.legend.push(Layer::new(vec![mark]).named(name));
        }
    }

    /// Box sides behind the content with ticks, grid and titles.
    fn axes(&self) -> Layer<'static> {
        let (sa, ca) = self.camera.azimuth.to_radians().sin_cos();
        // The far side of each axis, as −1 or 1.
        let far = [
            if ca > 0. { -1. } else { 1. },
            if sa > 0. { -1. } else { 1. },
            if self.camera.elevation >= 0. { -1. } else { 1. },
        ];
        let corner = |p: [f64; 3]| self.turn([p[0] * BOX[0], p[1] * BOX[1], p[2] * BOX[2]]).0;
        let guide = Pen::new([130, 140, 155, 110], 0.8);
        let edge = Pen::new([90, 100, 115, 255], 1.1);
        let mut sides = Vec::new();
        for axis in 0..3 {
            let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
            let ring = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[a, b]| {
                let mut p = [0.; 3];
                p[axis] = far[axis];
                p[u] = a;
                p[v] = b;
                corner(p)
            });
            sides.push(Polygon::filled(ring.to_vec(), [120, 135, 160, 16]).outlined(guide.clone()));
        }
        let mut grid = Vec::new();
        let mut frame = Vec::new();
        let mut marks = Vec::new();
        for axis in 0..3 {
            let [low, high] = self.ranges[axis];
            let names = self.categories.get(axis).and_then(Option::as_ref);
            let ticks = match names {
                Some(names) => (0..names.len()).map(|i| i as f64).collect(),
                None => nice_ticks_with_step(low, high, 5).0,
            };
            let room = (high - low) * 1e-9;
            let ticks: Vec<_> = ticks
                .into_iter()
                .filter(|t| (low - room..=high + room).contains(t))
                .collect();
            let texts = match names {
                Some(names) => ticks.iter().map(|t| names[*t as usize].clone()).collect(),
                None => tick_labels(&ticks),
            };
            // Labels run along the near edge on the floor, or for Z along the
            // side edge at the left.
            let mut base = [0.; 3];
            if axis == 2 {
                let sides = [[-far[0], far[1]], [far[0], -far[1]]];
                let left = |s: &[f64; 2]| corner([s[0], s[1], 0.])[0];
                let side = if left(&sides[0]) < left(&sides[1]) {
                    sides[0]
                } else {
                    sides[1]
                };
                base[0] = side[0];
                base[1] = side[1];
            } else {
                base[1 - axis] = -far[1 - axis];
                base[2] = far[2];
            }
            let center = corner([0., 0., base[2]]);
            let along = |t: f64| {
                let mut p = base;
                p[axis] = t;
                p
            };
            let outward = {
                let middle = corner(along(0.));
                let d = [middle[0] - center[0], middle[1] - center[1]];
                if axis == 2 {
                    [-1., 0.]
                } else {
                    let length = d[0].hypot(d[1]).max(1e-9);
                    [d[0] / length, d[1] / length]
                }
            };
            for (&tick, text) in ticks.iter().zip(texts) {
                let t = 2. * (tick - low) / (high - low) - 1.;
                for other in (0..3).filter(|o| *o != axis) {
                    let third = 3 - axis - other;
                    let mut p = [0.; 3];
                    p[axis] = t;
                    p[third] = far[third];
                    let ends = [-1., 1.].map(|s| {
                        let mut p = p;
                        p[other] = s;
                        corner(p)
                    });
                    grid.push(ends);
                }
                let label = Label::new(text, corner(along(t))).sized(8.);
                let label = if axis == 2 {
                    label.anchored([1., 0.5]).shifted([-7., 0.])
                } else {
                    label.shifted([outward[0] * 14., -outward[1] * 14.])
                };
                marks.push(Mark::Text(label));
            }
            frame.push([corner(along(-1.)), corner(along(1.))]);
            let mut title = Label::new(&self.names[axis], corner(along(0.))).sized(9.5);
            if axis == 2 {
                title.rotation = 90.;
                title = title.shifted([-52., 0.]);
            } else {
                title = title.shifted([outward[0] * 40., -outward[1] * 34.]);
            }
            marks.push(Mark::Text(title));
        }
        let lines = |lines, pen| Mark::Segments {
            lines,
            pen,
            colors: None,
            arrow: None,
        };
        let mut all = vec![
            Mark::Polygons(sides),
            lines(grid, guide),
            lines(frame, edge),
        ];
        all.extend(marks);
        Layer::new(all).ordered(-20)
    }

    /// Sort everything from back to front.
    pub fn build(mut self) -> Built {
        self.close_ranges()?;
        // The size stays the same while the camera turns around the box.
        let mut size = [0.0_f64, f64::INFINITY, f64::NEG_INFINITY];
        let turned = self.camera.azimuth;
        for step in 0..12 {
            self.camera.azimuth = f64::from(step) * 7.5;
            for corner in 0..8 {
                let side = |bit: usize| if corner >> bit & 1 == 0 { -1. } else { 1. };
                let ([x, y], _) = self.turn([0, 1, 2].map(|i| side(i) * BOX[i]));
                size = [size[0].max(x.abs()), size[1].min(y), size[2].max(y)];
            }
        }
        self.camera.azimuth = turned;
        let [wide, low, high] = size;
        let axes = self
            .axes()
            .bounded([-wide - 0.3, wide + 0.2, low - 0.25, high + 0.05]);
        let mut shapes: Vec<_> = self.items.iter().map(|item| self.shape(item)).collect();
        shapes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut marks: Vec<Mark<'static>> = Vec::new();
        for (_, item) in shapes {
            match item {
                Shape::Face(polygon) => match marks.last_mut() {
                    Some(Mark::Polygons(faces)) => faces.push(polygon),
                    _ => marks.push(Mark::Polygons(vec![polygon])),
                },
                Shape::Line(line, pen) => match marks.last_mut() {
                    Some(Mark::Segments {
                        lines, pen: own, ..
                    }) if *own == pen => lines.push(line),
                    _ => marks.push(Mark::Segments {
                        lines: vec![line],
                        pen,
                        colors: None,
                        arrow: None,
                    }),
                },
                Shape::Point([px, py], color, diameter) => {
                    if let Some(Mark::Markers {
                        x,
                        y,
                        colors: Some(colors),
                        sizes: Some(sizes),
                        ..
                    }) = marks.last_mut()
                    {
                        x.to_mut().push(px);
                        y.to_mut().push(py);
                        colors.push(color);
                        sizes.push(diameter);
                    } else {
                        marks.push(Mark::Markers {
                            x: vec![px].into(),
                            y: vec![py].into(),
                            style: crate::MarkerStyle::default(),
                            color,
                            colors: Some(vec![color]),
                            sizes: Some(vec![diameter]),
                        });
                    }
                }
            }
        }
        let mut layer = Layer::new(marks);
        layer.color_scale = self.scale;
        let mut layers = vec![axes, layer];
        layers.extend(self.legend);
        Ok(Plot::bare(layers))
    }
}

/// How [`Scene::surface`] draws its cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfaceStyle {
    #[default]
    Shaded,
    /// Shaded cells with their edges.
    Mesh,
    /// Edges that hide what is behind them.
    Wireframe,
}

/// Values per point with a ramp, for [`Scene::points`].
pub type Values<'v> = Option<(&'v [f64], &'v [[u8; 3]])>;

impl Scene {
    /// Heights on a grid. Rows follow Y.
    pub fn surface(
        &mut self,
        [x, y, z]: [&[f64]; 3],
        kind: SurfaceStyle,
        colors: &[[u8; 3]],
        alpha: f64,
        background: Rgba,
    ) -> Result<(), String> {
        let [columns, rows] = [x.len(), y.len()];
        if columns < 2 || rows < 2 || z.len() != columns * rows {
            return Err("Expected at least 2 by 2 heights and one per grid point".into());
        }
        let at = |r: usize, c: usize| [x[c], y[r], z[r * columns + c]];
        self.include((0..rows).flat_map(|r| (0..columns).map(move |c| at(r, c))));
        let scale = ColorScale::over(z, None, colors.to_vec())?;
        // More cells than this are smaller than a pixel in most outputs.
        let lines = |n: usize| {
            let mut picks: Vec<_> = (0..n).step_by(n.div_ceil(240)).collect();
            if picks.last() != Some(&(n - 1)) {
                picks.push(n - 1);
            }
            picks
        };
        let (rs, cs) = (lines(rows), lines(columns));
        for r in rs.windows(2) {
            for c in cs.windows(2) {
                let corners = [
                    at(r[0], c[0]),
                    at(r[0], c[1]),
                    at(r[1], c[1]),
                    at(r[1], c[0]),
                ];
                let mean = corners.iter().map(|p| p[2]).sum::<f64>() / 4.;
                if !mean.is_finite() {
                    continue;
                }
                let color = with_alpha(scale.color(mean), alpha);
                match kind {
                    SurfaceStyle::Shaded => self.face(&corners, color, None),
                    SurfaceStyle::Mesh => {
                        let pen = Pen::new([20, 30, 45, 120], 0.5);
                        self.face(&corners, color, Some(pen));
                    }
                    // Shading would tint the cells that cover the back.
                    SurfaceStyle::Wireframe => self.items.push(Item::Face {
                        corners: corners.to_vec(),
                        color: background,
                        edge: Some(Pen::new(color, 1.)),
                        shaded: false,
                        anchor: None,
                    }),
                }
            }
        }
        self.scale.get_or_insert(scale);
        Ok(())
    }

    pub fn points(
        &mut self,
        [x, y, z]: [&[f64]; 3],
        values: Values<'_>,
        style: &Style,
    ) -> Result<(), String> {
        let count = same_length(&[x, y, z])?;
        let points = (0..count).map(|i| [x[i], y[i], z[i]]);
        self.include(points.clone());
        let scale = match values {
            Some((values, _)) if values.len() != count => {
                return Err("Expected one color value per point".into())
            }
            Some((values, ramp)) => Some((ColorScale::over(values, None, ramp.to_vec())?, values)),
            None => None,
        };
        for (i, p) in points.enumerate().filter(|(_, p)| whole(&[*p])) {
            let color = scale
                .as_ref()
                .map_or(style.color, |(scale, values)| scale.color(values[i]));
            self.items
                .push(Item::Point(p, color, style.marker.diameter));
        }
        if let Some((scale, _)) = scale {
            self.scale.get_or_insert(scale);
        }
        let swatch = Layer::markers(Vec::new(), Vec::new(), style.marker, style.color);
        self.entry(&style.name, swatch.marks[0].clone());
        Ok(())
    }

    pub fn line(&mut self, [x, y, z]: [&[f64]; 3], style: &Style) -> Result<(), String> {
        let count = same_length(&[x, y, z])?;
        let points: Vec<_> = (0..count).map(|i| [x[i], y[i], z[i]]).collect();
        self.include(points.iter().copied());
        for pair in points.windows(2).filter(|p| whole(p)) {
            self.items.push(Item::Line([pair[0], pair[1]], style.pen()));
        }
        let swatch = Layer::line(Vec::new(), Vec::new(), style.pen());
        self.entry(&style.name, swatch.marks[0].clone());
        Ok(())
    }

    /// A triangle mesh in one color or colored by height.
    pub fn mesh(
        &mut self,
        [x, y, z]: [&[f64]; 3],
        faces: &[[usize; 3]],
        color: Option<Rgba>,
        ramp: &[[u8; 3]],
    ) -> Result<(), String> {
        let count = same_length(&[x, y, z])?;
        if faces.iter().flatten().any(|i| *i >= count) {
            return Err("A triangle refers to a missing point".into());
        }
        let points: Vec<_> = (0..count).map(|i| [x[i], y[i], z[i]]).collect();
        self.include(points.iter().copied());
        let scale = ColorScale::over(z, None, ramp.to_vec())?;
        for face in faces {
            let corners = face.map(|i| points[i]);
            let mean = corners.iter().map(|p| p[2]).sum::<f64>() / 3.;
            self.face(&corners, color.unwrap_or_else(|| scale.color(mean)), None);
        }
        if color.is_none() {
            self.scale.get_or_insert(scale);
        }
        Ok(())
    }

    /// Surface where a volume reaches `level`. `values` varies fastest in Z,
    /// then Y, then X.
    pub fn isosurface(
        &mut self,
        axes: [&[f64]; 3],
        values: &[f64],
        level: f64,
        color: Rgba,
        name: &str,
    ) -> Result<(), String> {
        let ends = axes.map(|a| crate::layer::range(a.iter().copied()).unwrap_or([0., 1.]));
        self.include([0, 1].map(|k| ends.map(|e| e[k])));
        let (points, faces) = isosurface::contour(axes, values, level)?;
        if faces.is_empty() {
            return Err(format!(
                "The level {level} lies outside the range of the values"
            ));
        }
        for face in &faces {
            self.face(&face.map(|i| points[i]), color, None);
        }
        self.entry(
            name,
            Mark::Polygons(vec![Polygon::filled(Vec::new(), color)]),
        );
        Ok(())
    }

    /// Bars standing on a grid of named columns and rows. Rows follow Y.
    pub fn bars(
        &mut self,
        [columns, rows]: [&[String]; 2],
        z: &[f64],
        colors: &[[u8; 3]],
    ) -> Result<(), String> {
        let [nx, ny] = [columns.len(), rows.len()];
        let valid = z.iter().all(|v| v.is_finite() && *v >= 0.);
        if nx == 0 || ny == 0 || z.len() != nx * ny || !valid {
            return Err("Expected one height of zero or more per row and column".into());
        }
        let top = z.iter().copied().fold(0., f64::max);
        if top <= 0. {
            return Err("Expected a positive height".into());
        }
        self.include([[-0.6, -0.6, 0.], [nx as f64 - 0.4, ny as f64 - 0.4, top]]);
        self.categories = [columns, rows].map(|names| Some(names.to_vec()));
        let scale = ColorScale::over(z, Some([0., top]), colors.to_vec())?;
        let half = 0.36;
        let (sa, ca) = self.camera.azimuth.to_radians().sin_cos();
        // Only the sides that face the camera can be seen.
        let [sx, sy] = [ca, sa].map(|v| if v > 0. { half } else { -half });
        for (index, &height) in z.iter().enumerate() {
            let [x, y] = [(index % nx) as f64, (index / nx) as f64];
            let [x0, x1, y0, y1] = [x - half, x + half, y - half, y + half];
            let sides = [
                [
                    [x + sx, y0, 0.],
                    [x + sx, y1, 0.],
                    [x + sx, y1, height],
                    [x + sx, y0, height],
                ],
                [
                    [x0, y + sy, 0.],
                    [x1, y + sy, 0.],
                    [x1, y + sy, height],
                    [x0, y + sy, height],
                ],
                [
                    [x0, y0, height],
                    [x1, y0, height],
                    [x1, y1, height],
                    [x0, y1, height],
                ],
            ];
            // Whole bars are sorted, because their faces overlap in depth.
            for (order, corners) in sides.into_iter().enumerate() {
                self.items.push(Item::Face {
                    corners: corners.to_vec(),
                    color: scale.color(height),
                    edge: Some(Pen::new([20, 30, 45, 70], 0.5)),
                    shaded: true,
                    anchor: Some(([x, y, 0.], order)),
                });
            }
        }
        self.scale.get_or_insert(scale);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_keeps_up_and_sorts_by_distance() {
        let names = || ["", "", ""].map(String::from);
        let camera = Camera {
            azimuth: 0.,
            elevation: 0.,
        };
        let mut scene = Scene::new(camera, names()).unwrap();
        scene.include([[0.; 3], [1.; 3]]);
        scene.close_ranges().unwrap();
        let (low, _) = scene.project([0.5, 0.5, 0.]);
        let (high, _) = scene.project([0.5, 0.5, 1.]);
        assert!(high[1] > low[1] && (high[0] - low[0]).abs() < 1e-12);
        // Seen from +X, larger X is closer and +Y is on the right.
        assert!(scene.project([1., 0.5, 0.5]).1 > scene.project([0., 0.5, 0.5]).1);
        assert!(scene.project([0.5, 1., 0.5]).0[0] > 0.);
        let steep = Camera {
            elevation: 100.,
            ..camera
        };
        assert!(Scene::new(steep, names()).is_err());
        assert!(Scene::new(camera, names()).unwrap().build().is_err());
    }
}
