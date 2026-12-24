use super::{
    glyph_coverage::{GlyphCoverage, Point},
    markup, premultiply,
    vector::TextLabel,
};
use rustybuzz::{shape, ttf_parser, Face, UnicodeBuffer};
use skrifa::{
    instance::{LocationRef, Size},
    outline::{
        DrawError, DrawSettings, HintingInstance, OutlineGlyph, OutlineGlyphCollection, OutlinePen,
        Target,
    },
    FontRef, GlyphId, MetadataProvider,
};
use std::{cell::RefCell, collections::BTreeMap};
use tiny_skia::{Paint, Path, PathBuilder, Pixmap, Transform};

pub(super) struct Font<'a> {
    shaper: Face<'a>,
    outlines: OutlineGlyphCollection<'a>,
    hinting: RefCell<BTreeMap<u32, Option<HintingInstance>>>,
    fallback: Vec<Font<'a>>,
}

/// A piece of a line in another size, height or font.
struct Part {
    /// Index of a fallback font, or `None` for the main one.
    font: Option<usize>,
    run: GlyphRun,
    at: [f32; 2],
}

pub(super) struct GlyphRun {
    positions: Vec<(GlyphId, f32, f32)>,
    width: f32,
    pixels: f32,
    hinted: bool,
    /// Pieces of a composed line. `positions` is empty then.
    parts: Vec<Part>,
    text: String,
}

impl<'a> Font<'a> {
    pub(super) fn vector_path(
        &self,
        run: &GlyphRun,
        baseline: [f64; 2],
        transform: Transform,
    ) -> Option<Path> {
        let mut path = PathBuilder::new();
        self.push_outlines(run, baseline, &mut path);
        path.finish()?.transform(transform)
    }

    fn part_font(&self, part: &Part) -> &Self {
        part.font.map_or(self, |index| &self.fallback[index])
    }

    fn push_outlines(&self, run: &GlyphRun, baseline: [f64; 2], path: &mut PathBuilder) {
        for part in &run.parts {
            let at = [0, 1].map(|i| baseline[i] + f64::from(part.at[i]));
            self.part_font(part).push_outlines(&part.run, at, path);
        }
        for &(glyph, x, y) in &run.positions {
            if let Some(glyph) = self.outlines.get(glyph) {
                let mut pen = VectorPen {
                    path,
                    origin: [baseline[0] as f32 + x, baseline[1] as f32 + y],
                };
                let settings =
                    DrawSettings::unhinted(Size::new(run.pixels), LocationRef::default());
                let _ = glyph.draw(settings, &mut pen);
            }
        }
    }

    pub fn add_fallback(&mut self, bytes: &'a [u8]) -> Result<(), &'static str> {
        self.fallback.push(Font::parse(bytes)?);
        Ok(())
    }

    fn covers(&self, character: char) -> bool {
        character.is_control()
            || character.is_whitespace()
            || self.shaper.as_ref().glyph_index(character).is_some()
    }

    /// The main font when it has `character` or no other font does.
    fn font_for(&self, character: char) -> Option<usize> {
        if self.covers(character) {
            return None;
        }
        self.fallback.iter().position(|font| font.covers(character))
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, &'static str> {
        let shaper = Face::from_slice(bytes, 0).ok_or("Invalid TrueType/OpenType font")?;
        let font = FontRef::from_index(bytes, 0).map_err(|_| "Invalid OpenType outlines")?;
        Ok(Self {
            shaper,
            outlines: font.outline_glyphs(),
            hinting: RefCell::new(BTreeMap::new()),
            fallback: Vec::new(),
        })
    }

    fn scale(&self, pixels: f32) -> f32 {
        pixels / f32::from(self.shaper.as_ref().units_per_em())
    }

    fn with_hinting<T>(
        &self,
        pixels: f32,
        enabled: bool,
        f: impl FnOnce(Option<&HintingInstance>) -> T,
    ) -> T {
        if !enabled {
            return f(None);
        }
        let mut instances = self.hinting.borrow_mut();
        let instance = instances.entry(pixels.to_bits()).or_insert_with(|| {
            HintingInstance::new(
                &self.outlines,
                Size::new(pixels),
                LocationRef::default(),
                Target::default(),
            )
            .ok()
        });
        f(instance.as_ref())
    }

    fn design_metrics(&self, pixels: f32) -> (f32, f32) {
        let scale = self.scale(pixels);
        let font = self.shaper.as_ref();
        let (ascender, descender) = font
            .tables()
            .os2
            .filter(|os2| !os2.use_typographic_metrics())
            .map_or(
                (f32::from(font.ascender()), -f32::from(font.descender())),
                |os2| {
                    (
                        f32::from(os2.windows_ascender()),
                        -f32::from(os2.windows_descender()),
                    )
                },
            );
        (fixed(ascender * scale), fixed(descender * scale))
    }

    fn line_metrics(&self, pixels: f32) -> (f32, f32) {
        let (ascent, descent) = self.design_metrics(pixels);
        (ascent.round(), descent.round())
    }

    pub fn height(&self, pixels: f32) -> f32 {
        let (ascent, descent) = self.line_metrics(pixels);
        ascent + descent
    }

    pub fn baseline_offset(&self, pixels: f32) -> f32 {
        let (ascent, descent) = self.line_metrics(pixels);
        (ascent - descent) * 0.5
    }

    pub fn document_baseline(&self, pixels: f32, row_height: f32) -> f32 {
        let (ascent, descent) = self.design_metrics(pixels);
        (row_height - (ascent + descent).ceil()) * 0.5 + ascent
    }

    pub fn run(&self, text: &str, pixels: f32) -> GlyphRun {
        self.shape_run(text, pixels, true)
    }

    pub fn design_run(&self, text: &str, pixels: f32) -> GlyphRun {
        self.shape_run(text, pixels, false)
    }

    fn shape_run(&self, text: &str, pixels: f32, hinted: bool) -> GlyphRun {
        let spans = markup::parse(text);
        if spans.is_none() && text.chars().all(|c| self.font_for(c).is_none()) {
            return self.shape_plain(text, pixels, hinted);
        }
        let spans = spans.unwrap_or_else(|| vec![markup::Span::plain(text)]);
        let mut run = GlyphRun {
            positions: Vec::new(),
            width: 0.0,
            pixels,
            hinted,
            parts: Vec::new(),
            text: String::new(),
        };
        // Start and end of the last script, so that another one can sit above it.
        let mut script: Option<(f32, f32, bool)> = None;
        for span in &spans {
            let size = (pixels * span.size).max(1.0);
            let raised = span.rise > 0.0;
            let mut x = match script {
                Some((start, _, up)) if span.rise != 0.0 && up != raised => start,
                Some((_, end, _)) => end,
                None => run.width,
            };
            let start = x;
            let mut rest = &span.text[..];
            while let Some(first) = rest.chars().next() {
                let font = self.font_for(first);
                let end = rest
                    .char_indices()
                    .find(|(_, c)| !c.is_whitespace() && self.font_for(*c) != font)
                    .map_or(rest.len(), |(index, _)| index);
                let owner = font.map_or(self, |index| &self.fallback[index]);
                let piece = owner.shape_plain(&rest[..end], size, hinted);
                let width = piece.width;
                run.parts.push(Part {
                    font,
                    run: piece,
                    at: [x, -span.rise * pixels],
                });
                x += width;
                rest = &rest[end..];
            }
            run.text.push_str(&span.text);
            let widest = script.map_or(x, |(_, end, _)| end.max(x)).max(run.width);
            script = (span.rise != 0.0).then_some((start, widest, raised));
            run.width = widest;
        }
        run
    }

    fn shape_plain(&self, text: &str, pixels: f32, hinted: bool) -> GlyphRun {
        let mut input = UnicodeBuffer::new();
        input.push_str(text);
        input.guess_segment_properties();
        let shaped = shape(&self.shaper, &[], input);
        let scale = self.scale(pixels);
        self.with_hinting(pixels, hinted, |hinting| {
            let mut positions = Vec::with_capacity(shaped.len());
            let mut x = 0.0;
            let mut y = 0.0;
            for (glyph, point) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                let id = GlyphId::new(glyph.glyph_id);
                positions.push((
                    id,
                    x + fixed(point.x_offset as f32 * scale),
                    -y - fixed(point.y_offset as f32 * scale),
                ));
                let advance = fixed(point.x_advance as f32 * scale);
                let hinted_advance = hinting
                    .filter(|_| point.x_advance != 0)
                    .and_then(|hinting| {
                        self.outlines
                            .get(id)?
                            .draw(DrawSettings::hinted(hinting, false), &mut MetricsPen)
                            .ok()?
                            .advance_width
                    });
                x += hinted_advance.map_or(advance, |width| {
                    let original = self
                        .shaper
                        .glyph_hor_advance(ttf_parser::GlyphId(glyph.glyph_id as u16))
                        .unwrap_or(0);
                    width + fixed((point.x_advance - i32::from(original)) as f32 * scale)
                });
                y += fixed(point.y_advance as f32 * scale);
            }
            GlyphRun {
                positions,
                width: x,
                pixels,
                hinted,
                parts: Vec::new(),
                text: text.to_owned(),
            }
        })
    }

    pub fn paint(
        &self,
        target: &mut Pixmap,
        run: &GlyphRun,
        baseline: [f64; 2],
        color: [u8; 4],
        transform: Transform,
    ) {
        for part in &run.parts {
            let at = [0, 1].map(|i| baseline[i] + f64::from(part.at[i]));
            self.part_font(part)
                .paint(target, &part.run, at, color, transform);
        }
        let preserve_hinting = run.hinted
            && transform.sx == transform.sy
            && transform.kx == -transform.ky
            && transform.sx * transform.sy - transform.kx * transform.ky == 1.0;
        self.with_hinting(run.pixels, preserve_hinting, |hinting| {
            for &(glyph, x, y) in &run.positions {
                let Some(glyph) = self.outlines.get(glyph) else {
                    continue;
                };
                let device_fixed = |value: f64| (value * 64.0).trunc() / 64.0;
                // The text layout stores the logical origin before the paint
                // transform. Quantizing only afterward can move a glyph by a pixel.
                let x = device_fixed(baseline[0]) + f64::from(x);
                let y = device_fixed(baseline[1]) + f64::from(y);
                let px = device_fixed(
                    f64::from(transform.sx) * x
                        + f64::from(transform.kx) * y
                        + f64::from(transform.tx),
                );
                let py = device_fixed(
                    f64::from(transform.ky) * x
                        + f64::from(transform.sy) * y
                        + f64::from(transform.ty),
                );
                let px = if run.hinted {
                    px.floor()
                } else {
                    ((px + 1.0 / 64.0) * 4.0).floor() * 0.25
                };
                let mut outline = Outline {
                    edges: Vec::new(),
                    contour_start: [0; 2],
                    position: [0; 2],
                    transform: Transform {
                        tx: px as f32,
                        ty: py.round() as f32,
                        ..transform
                    },
                };
                let drawn = hinting.map_or_else(
                    || DrawSettings::unhinted(Size::new(run.pixels), LocationRef::default()),
                    |instance| DrawSettings::hinted(instance, false),
                );
                if hinting.is_none() && outline.unhinted_glyf(&glyph, run.pixels).is_ok() {
                    outline.rasterize(target, premultiply(color));
                } else {
                    outline.edges.clear();
                    if glyph.draw(drawn, &mut outline).is_ok() {
                        outline.rasterize(target, premultiply(color));
                    }
                }
            }
        });
    }
}

impl GlyphRun {
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Characters and placement for a vector page.
    pub fn label(&self, baseline: [f64; 2], transform: Transform) -> TextLabel {
        let mut ends = [
            tiny_skia::Point::from_xy(baseline[0] as f32, baseline[1] as f32),
            tiny_skia::Point::from_xy(baseline[0] as f32 + 1.0, baseline[1] as f32),
        ];
        transform.map_points(&mut ends);
        let [dx, dy] = [ends[1].x - ends[0].x, ends[1].y - ends[0].y];
        let scale = dx.hypot(dy).max(f32::MIN_POSITIVE);
        TextLabel {
            text: self.text.clone(),
            at: [ends[0].x, ends[0].y],
            along: [dx / scale, dy / scale],
            size: self.pixels * scale,
            width: self.width * scale,
        }
    }
}

pub(super) fn paint(color: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint
}

fn fixed(value: f32) -> f32 {
    (value * 64.0).trunc() / 64.0
}

struct MetricsPen;

struct VectorPen<'a> {
    path: &'a mut PathBuilder,
    origin: [f32; 2],
}

impl VectorPen<'_> {
    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [self.origin[0] + x, self.origin[1] - y]
    }
}

impl OutlinePen for VectorPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let [x, y] = self.point(x, y);
        self.path.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let [x, y] = self.point(x, y);
        self.path.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let [a, b] = self.point(a, b);
        let [x, y] = self.point(x, y);
        self.path.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let [a, b] = self.point(a, b);
        let [c, d] = self.point(c, d);
        let [x, y] = self.point(x, y);
        self.path.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

impl OutlinePen for MetricsPen {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

struct Outline {
    edges: Vec<[Point; 2]>,
    contour_start: Point,
    position: Point,
    transform: Transform,
}

impl Outline {
    fn unhinted_glyf(&mut self, glyph: &OutlineGlyph<'_>, pixels: f32) -> Result<(), DrawError> {
        glyph.with_scaled_glyf_outline(Size::new(pixels), LocationRef::default(), None, |scaled| {
            let mut start = 0;
            for &last in scaled.contours.iter() {
                let end = usize::from(last) + 1;
                let points = scaled.points.get(start..end).ok_or(DrawError::Malformed)?;
                let flags = scaled.flags.get(start..end).ok_or(DrawError::Malformed)?;
                let points = points
                    .iter()
                    .zip(flags)
                    .map(|(point, flag)| {
                        let coordinates =
                            [i64::from(point.x.to_bits()), i64::from(point.y.to_bits())];
                        (self.transform_point(coordinates), flag.is_on_curve())
                    })
                    .collect::<Vec<_>>();
                self.quadratic_contour(&points);
                start = end;
            }
            Ok(())
        })
    }

    fn point(&self, x: f32, y: f32) -> Point {
        self.transform_point([(x * 64.0).round() as i64, (y * 64.0).round() as i64])
    }

    fn transform_point(&self, [x, y]: Point) -> Point {
        let t = self.transform;
        let scale = |coefficient: f32, position: i64| {
            let value = (coefficient * 65536.0) as i64 * position;
            (value.abs() + 32768) / 65536 * value.signum()
        };
        [
            scale(t.sx, x) + scale(-t.kx, y) + (t.tx * 64.0) as i64,
            scale(-t.ky, x) + scale(t.sy, y) - (t.ty * 64.0) as i64,
        ]
        .map(|v| v * 4)
    }

    fn edge_to(&mut self, end: Point) {
        self.edges.push([self.position, end]);
        self.position = end;
    }

    fn quadratic_contour(&mut self, points: &[(Point, bool)]) {
        let Some(&(first, on_curve)) = points.first() else {
            return;
        };
        let (last, last_on_curve) = points[points.len() - 1];
        // Midpoints belong to the transformed 26.6 lattice. The bitmap
        // origin is integral, so halving in that lattice commutes with it.
        let midpoint = |a: Point, b: Point| [0, 1].map(|i| (a[i] + b[i]).div_euclid(8) * 4);
        let (start, rest) = if on_curve {
            (first, &points[1..])
        } else if last_on_curve {
            (last, &points[..points.len() - 1])
        } else {
            (midpoint(first, last), points)
        };
        self.position = start;
        let mut control = None;
        for &(point, on_curve) in rest {
            match (control, on_curve) {
                (Some(a), true) => {
                    self.quadratic(a, point);
                    control = None;
                }
                (Some(a), false) => {
                    self.quadratic(a, midpoint(a, point));
                    control = Some(point);
                }
                (None, true) => self.edge_to(point),
                (None, false) => control = Some(point),
            }
        }
        if let Some(a) = control {
            self.quadratic(a, start);
        } else {
            self.edge_to(start);
        }
    }

    fn rasterize(self, target: &mut Pixmap, color: [u8; 4]) {
        if self.edges.is_empty() {
            return;
        }
        let mut low = [i64::MAX; 2];
        let mut high = [i64::MIN; 2];
        for point in self.edges.iter().flatten() {
            for axis in 0..2 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        let [width, height] = [target.width() as i64, target.height() as i64];
        let bounds = [
            (low[0] >> 8).max(0),
            (low[1] >> 8).max(-height),
            ((high[0] + 255) >> 8).min(width),
            ((high[1] + 255) >> 8).min(0),
        ];
        if bounds[0] >= bounds[2]
            || bounds[1] >= bounds[3]
            || [0, 1]
                .into_iter()
                .any(|axis| high[axis] - low[axis] > 256 * 32_768)
        {
            return;
        }
        if let Some(mut raster) = GlyphCoverage::new(bounds) {
            for [start, end] in self.edges {
                raster.edge(start, end);
            }
            raster.paint(target, color);
        }
    }
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contour_start = self.point(x, y);
        self.position = self.contour_start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.edge_to(self.point(x, y));
    }

    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.quadratic(self.point(a, b), self.point(x, y));
    }

    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let start = self.position;
        let [p1, p2, end] = [self.point(a, b), self.point(c, d), self.point(x, y)];
        self.cubic([start, p1, p2, end], 10);
    }

    fn close(&mut self) {
        self.edge_to(self.contour_start);
    }
}

impl Outline {
    fn quadratic(&mut self, control: Point, end: Point) {
        let start = self.position;
        let mut curvature = [0, 1]
            .map(|i| (start[i] + end[i] - 2 * control[i]).abs())
            .into_iter()
            .max()
            .unwrap_or(0);
        let mut segments = 1_i64;
        while curvature > 64 && segments < 256 {
            curvature >>= 2;
            segments *= 2;
        }
        let denominator = segments * segments;
        for step in 1..segments {
            let rest = segments - step;
            let point = [0, 1].map(|i| {
                (rest * rest * start[i] + 2 * rest * step * control[i] + step * step * end[i])
                    .div_euclid(denominator)
            });
            self.edge_to(point);
        }
        self.edge_to(end);
    }

    fn cubic(&mut self, [start, a, b, end]: [Point; 4], depth: u8) {
        let deviation = [0, 1].into_iter().all(|i| {
            (2 * start[i] - 3 * a[i] + end[i]).abs() <= 128
                && (start[i] - 3 * b[i] + 2 * end[i]).abs() <= 128
        });
        if depth == 0 || deviation {
            self.edge_to(end);
            return;
        }
        let mid = |p: Point, q: Point| [0, 1].map(|i| (p[i] + q[i]) >> 1);
        let (a0, a1, a2) = (mid(start, a), mid(a, b), mid(b, end));
        let (b0, b1) = (mid(a0, a1), mid(a1, a2));
        let center = mid(b0, b1);
        self.cubic([start, a0, b0, center], depth - 1);
        self.cubic([center, b1, a2, end], depth - 1);
    }
}
