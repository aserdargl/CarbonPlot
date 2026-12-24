use flate2::{write::ZlibEncoder, Compression};
use std::{
    collections::BTreeSet,
    fmt::Write as _,
    io::{self, Write},
};
use tiny_skia::{Path, PathSegment, Rect, Transform};

pub(crate) type Color = [u8; 4];

pub(crate) struct VectorPage {
    size: [u32; 2],
    dots_per_meter: u32,
    shapes: Vec<Shape>,
}

struct Shape {
    path: Path,
    color: Color,
    stroke: Option<StrokeStyle>,
    clip: Option<Rect>,
    markers: Option<Markers>,
    label: Option<TextLabel>,
}

/// Dash lengths are multiples of the width.
#[derive(Clone)]
pub(crate) struct StrokeStyle {
    pub width: f64,
    pub dash: Vec<f64>,
    /// Square ends, as opposed to ends at the last point.
    pub square: bool,
}

impl StrokeStyle {
    pub fn new(width: f64) -> Self {
        Self {
            width,
            dash: Vec::new(),
            square: true,
        }
    }

    fn lengths(&self) -> String {
        let lengths = self.dash.iter().map(|v| (v * self.width).to_string());
        lengths.collect::<Vec<_>>().join(" ")
    }
}

/// Characters behind a glyph outline, for search, selection and screen readers.
pub(crate) struct TextLabel {
    pub text: String,
    /// Start of the baseline.
    pub at: [f32; 2],
    /// Unit vector along the baseline.
    pub along: [f32; 2],
    pub size: f32,
    pub width: f32,
}

/// Copies of a filled path, stored once in the file.
struct Markers {
    outline: Option<(Color, f64)>,
    at: Vec<[f32; 2]>,
}

impl VectorPage {
    pub fn new(size: [u32; 2], dots_per_meter: u32) -> Self {
        Self {
            size,
            dots_per_meter,
            shapes: Vec::new(),
        }
    }

    pub fn fill(&mut self, path: Path, color: Color) {
        self.fill_clipped(path, color, None);
    }

    pub fn fill_clipped(&mut self, path: Path, color: Color, clip: Option<Rect>) {
        self.shapes.push(Shape {
            path,
            color,
            stroke: None,
            clip,
            markers: None,
            label: None,
        });
    }

    /// Glyph outlines together with their characters.
    pub fn text(&mut self, path: Path, color: Color, label: TextLabel) {
        self.fill(path, color);
        if let Some(shape) = self.shapes.last_mut() {
            shape.label = Some(label);
        }
    }

    /// Draw `path` moved to every position.
    pub fn markers(
        &mut self,
        path: Path,
        color: Color,
        outline: Option<(Color, f64)>,
        at: Vec<[f32; 2]>,
        clip: Option<Rect>,
    ) {
        self.shapes.push(Shape {
            path,
            color,
            stroke: None,
            clip,
            markers: Some(Markers { outline, at }),
            label: None,
        });
    }

    pub fn stroke(&mut self, path: Path, color: Color, style: StrokeStyle, clip: Option<Rect>) {
        self.shapes.push(Shape {
            path,
            color,
            stroke: Some(style),
            clip,
            markers: None,
            label: None,
        });
    }

    /// Add another page's shapes at an offset.
    pub fn append(&mut self, page: Self, [x, y]: [f32; 2]) -> Option<()> {
        for mut shape in page.shapes {
            if let Some(markers) = &mut shape.markers {
                for at in &mut markers.at {
                    *at = [at[0] + x, at[1] + y];
                }
            } else {
                shape.path = shape.path.transform(Transform::from_translate(x, y))?;
            }
            if let Some(label) = &mut shape.label {
                label.at = [label.at[0] + x, label.at[1] + y];
            }
            shape.clip = match shape.clip {
                Some(rect) => Some(rect.transform(Transform::from_translate(x, y))?),
                None => None,
            };
            self.shapes.push(shape);
        }
        Some(())
    }

    pub fn write_svg(&self, output: &mut impl Write, clip: Option<&Path>) -> io::Result<()> {
        let [width, height] = self.size;
        writeln!(
            output,
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
        )?;
        let mut data = String::new();
        if let Some(clip) = clip {
            svg_path(&mut data, clip);
            writeln!(
                output,
                r#"<defs><clipPath id="chart-clip" clipPathUnits="userSpaceOnUse"><path d="{data}"/></clipPath></defs><g clip-path="url(#chart-clip)">"#
            )?;
        }
        // Shapes of one chart share a few clips. Definitions stay inside
        // `defs` because Qt's SVG viewer paints them elsewhere.
        let mut clips: Vec<Rect> = Vec::new();
        for (number, shape) in self.shapes.iter().enumerate() {
            let mut clip_id = None;
            if let Some(clip) = shape.clip {
                let known = clips.iter().rposition(|rect| *rect == clip);
                let index = known.unwrap_or(clips.len());
                if known.is_none() {
                    clips.push(clip);
                    writeln!(
                        output,
                        r#"<defs><clipPath id="clip-{index}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath></defs>"#,
                        clip.x(),
                        clip.y(),
                        clip.width(),
                        clip.height()
                    )?;
                }
                clip_id = Some(index);
            }
            data.clear();
            svg_path(&mut data, &shape.path);
            let [r, g, b, a] = shape.color;
            let alpha = f64::from(a) / 255.0;
            if let Some(markers) = &shape.markers {
                write!(
                    output,
                    r##"<defs><path id="marker-{number}" d="{data}" fill="#{r:02x}{g:02x}{b:02x}" fill-opacity="{alpha}""##
                )?;
                if let Some(([r, g, b, a], width)) = markers.outline {
                    let alpha = f64::from(a) / 255.0;
                    write!(
                        output,
                        r##" stroke="#{r:02x}{g:02x}{b:02x}" stroke-opacity="{alpha}" stroke-width="{width}" stroke-linejoin="bevel""##
                    )?;
                }
                writeln!(output, "/></defs>")?;
                match clip_id {
                    Some(index) => writeln!(output, r#"<g clip-path="url(#clip-{index})">"#)?,
                    None => writeln!(output, "<g>")?,
                }
                // Older viewers read only the `xlink` form of the reference.
                for [x, y] in &markers.at {
                    writeln!(
                        output,
                        r##"<use xlink:href="#marker-{number}" x="{x}" y="{y}"/>"##
                    )?;
                }
                writeln!(output, "</g>")?;
                continue;
            }
            write!(output, r##"<path d="{data}""##)?;
            if let Some(label) = &shape.label {
                write!(
                    output,
                    r#" role="img" aria-label="{}""#,
                    escaped(&label.text)
                )?;
            }
            if let Some(stroke) = &shape.stroke {
                let width = stroke.width;
                write!(
                    output,
                    r##" fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-opacity="{alpha}" stroke-width="{width}""##
                )?;
                output.write_all(if stroke.square {
                    br#" stroke-linecap="square" stroke-linejoin="bevel""#
                } else {
                    br#" stroke-linejoin="round""#
                })?;
                if !stroke.dash.is_empty() {
                    write!(output, r#" stroke-dasharray="{}""#, stroke.lengths())?;
                }
            } else {
                write!(
                    output,
                    r##" fill="#{r:02x}{g:02x}{b:02x}" fill-opacity="{alpha}""##
                )?;
            }
            if let Some(index) = clip_id {
                write!(output, r#" clip-path="url(#clip-{index})""#)?;
            }
            writeln!(output, "/>")?;
        }
        if clip.is_some() {
            writeln!(output, "</g>")?;
        }
        writeln!(output, "</svg>")
    }

    pub fn write_pdf(&self, output: &mut impl Write, clip: Option<&Path>) -> io::Result<()> {
        let [width, height] = self.size.map(f64::from);
        let points = 72.0 / (f64::from(self.dots_per_meter) * 0.0254);
        let mut stream = format!("{points} 0 0 {} 0 {} cm\n", -points, height * points);
        if let Some(clip) = clip {
            pdf_path(&mut stream, clip);
            stream.push_str("W n\n");
        }
        let mut states = BTreeSet::new();
        let mut characters = BTreeSet::new();
        let mut forms = Vec::new();
        for shape in &self.shapes {
            let [r, g, b, a] = shape.color;
            states.insert(a);
            let _ = writeln!(stream, "q /A{a} gs");
            if let Some(rect) = shape.clip {
                let _ = writeln!(
                    stream,
                    "{} {} {} {} re W n",
                    rect.x(),
                    rect.y(),
                    rect.width(),
                    rect.height()
                );
            }
            let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.0);
            if let Some(markers) = &shape.markers {
                let mut form = String::new();
                let _ = writeln!(form, "{r} {g} {b} rg");
                pdf_path(&mut form, &shape.path);
                form.push_str("f\n");
                if let Some(([r, g, b, a], width)) = markers.outline {
                    states.insert(a);
                    let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.0);
                    let _ = writeln!(form, "/A{a} gs {r} {g} {b} RG {width} w 2 j");
                    pdf_path(&mut form, &shape.path);
                    form.push_str("S\n");
                }
                let bounds = shape.path.bounds();
                let margin = markers.outline.map_or(0.0, |(_, width)| width as f32);
                let sides = [
                    bounds.left() - margin,
                    bounds.top() - margin,
                    bounds.right() + margin,
                    bounds.bottom() + margin,
                ];
                for [x, y] in &markers.at {
                    let _ = writeln!(stream, "q 1 0 0 1 {x} {y} cm /M{} Do Q", forms.len());
                }
                stream.push_str("Q\n");
                forms.push((form, sides));
                continue;
            }
            let stroke = shape.stroke.as_ref();
            if let Some(stroke) = stroke {
                let ends = if stroke.square { "2 J 2 j" } else { "0 J 1 j" };
                let _ = writeln!(stream, "{r} {g} {b} RG {} w {ends}", stroke.width);
                if !stroke.dash.is_empty() {
                    let _ = writeln!(stream, "[{}] 0 d", stroke.lengths());
                }
            } else {
                let _ = writeln!(stream, "{r} {g} {b} rg");
            }
            pdf_path(&mut stream, &shape.path);
            stream.push_str(if stroke.is_some() { "S Q\n" } else { "f Q\n" });
            if let Some(label) = &shape.label {
                pdf_label(&mut stream, label);
                characters.extend(label.text.encode_utf16());
            }
        }
        let mut resources = String::new();
        for a in states {
            let alpha = f64::from(a) / 255.0;
            let _ = write!(
                resources,
                "/A{a} << /Type /ExtGState /CA {alpha} /ca {alpha} >> "
            );
        }
        let states = format!("/ExtGState << {resources} >>");
        let mut names = String::new();
        for index in 0..forms.len() {
            let _ = write!(names, "/M{index} {} 0 R ", index + 5);
        }
        let first_font = forms.len() + 5;
        let font = if characters.is_empty() {
            String::new()
        } else {
            format!("/Font << /F0 {first_font} 0 R >> ")
        };
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << {states} {font}/XObject << {names}>> >> /Contents 4 0 R >>",
            width * points, height * points);
        let mut pdf = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut offsets = Vec::with_capacity(4 + forms.len());
        for (index, body) in [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            &page,
        ]
        .into_iter()
        .enumerate()
        {
            offsets.push(pdf.len());
            writeln!(pdf, "{} 0 obj\n{body}\nendobj", index + 1)?;
        }
        offsets.push(pdf.len());
        pdf_stream(&mut pdf, 4, "", &stream)?;
        for (index, (form, [l, t, r, b])) in forms.iter().enumerate() {
            offsets.push(pdf.len());
            let entries = format!(
                "/Type /XObject /Subtype /Form /BBox [{l} {t} {r} {b}] /Resources << {states} >> "
            );
            pdf_stream(&mut pdf, index + 5, &entries, form)?;
        }
        if !characters.is_empty() {
            for body in label_font(first_font) {
                offsets.push(pdf.len());
                writeln!(pdf, "{} 0 obj\n{body}\nendobj", offsets.len())?;
            }
            offsets.push(pdf.len());
            let number = offsets.len();
            pdf_stream(&mut pdf, number, "", &unicode_map(&characters))?;
        }
        let xref = pdf.len();
        let count = offsets.len() + 1;
        writeln!(pdf, "xref\n0 {count}\n0000000000 65535 f ")?;
        for offset in offsets {
            writeln!(pdf, "{offset:010} 00000 n ")?;
        }
        writeln!(
            pdf,
            "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        )?;
        output.write_all(&pdf)
    }
}

fn escaped(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            c if c.is_control() => output.push(' '),
            c => output.push(c),
        }
    }
    output
}

/// Invisible text over the outlines. Every character is one em wide in
/// [`label_font`], so horizontal scaling fits it to the drawn width.
fn pdf_label(stream: &mut String, label: &TextLabel) {
    let units: Vec<_> = label.text.encode_utf16().collect();
    if units.is_empty() || label.width <= 0.0 {
        return;
    }
    let stretch = 100.0 * label.width / (units.len() as f32 * label.size);
    let ([x, y], [dx, dy]) = (label.at, label.along);
    let _ = write!(
        stream,
        "BT 3 Tr /F0 {} Tf {stretch} Tz {dx} {dy} {dy} {} {x} {y} Tm <",
        label.size, -dx
    );
    for unit in units {
        let _ = write!(stream, "{unit:04X}");
    }
    stream.push_str("> Tj ET\n");
}

/// Objects of a font whose character codes are UTF-16 units.
fn label_font(first: usize) -> [String; 3] {
    let [descendant, descriptor, map] = [first + 1, first + 2, first + 3];
    [
        format!("<< /Type /Font /Subtype /Type0 /BaseFont /CarbonPlotText /Encoding /Identity-H /DescendantFonts [{descendant} 0 R] /ToUnicode {map} 0 R >>"),
        format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /CarbonPlotText /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} 0 R /DW 1000 >>"),
        "<< /Type /FontDescriptor /FontName /CarbonPlotText /Flags 4 /FontBBox [0 -200 1000 800] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>".into(),
    ]
}

fn unicode_map(characters: &BTreeSet<u16>) -> String {
    let mut map = String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapName /CarbonPlotText def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
    let characters: Vec<_> = characters.iter().collect();
    for chunk in characters.chunks(100) {
        let _ = writeln!(map, "{} beginbfchar", chunk.len());
        for unit in chunk {
            let _ = writeln!(map, "<{unit:04X}> <{unit:04X}>");
        }
        map.push_str("endbfchar\n");
    }
    map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    map
}

/// Streams longer than a short page are compressed.
fn pdf_stream(pdf: &mut Vec<u8>, number: usize, entries: &str, text: &str) -> io::Result<()> {
    let mut data = text.as_bytes();
    let packed;
    let mut filter = "";
    if data.len() > 4096 {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data)?;
        packed = encoder.finish()?;
        data = &packed;
        filter = "/Filter /FlateDecode ";
    }
    writeln!(
        pdf,
        "{number} 0 obj\n<< {entries}{filter}/Length {} >>\nstream",
        data.len()
    )?;
    pdf.extend_from_slice(data);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    Ok(())
}

fn svg_path(data: &mut String, path: &Path) {
    for segment in path.segments() {
        let _ = match segment {
            PathSegment::MoveTo(p) => write!(data, "M{} {} ", p.x, p.y),
            PathSegment::LineTo(p) => write!(data, "L{} {} ", p.x, p.y),
            PathSegment::QuadTo(p, q) => write!(data, "Q{} {} {} {} ", p.x, p.y, q.x, q.y),
            PathSegment::CubicTo(p, q, r) => {
                write!(data, "C{} {} {} {} {} {} ", p.x, p.y, q.x, q.y, r.x, r.y)
            }
            PathSegment::Close => write!(data, "Z "),
        };
    }
}

fn pdf_path(data: &mut String, path: &Path) {
    let mut current = tiny_skia::Point::zero();
    let mut start = current;
    for segment in path.segments() {
        let _ = match segment {
            PathSegment::MoveTo(p) => {
                current = p;
                start = p;
                writeln!(data, "{} {} m", p.x, p.y)
            }
            PathSegment::LineTo(p) => {
                current = p;
                writeln!(data, "{} {} l", p.x, p.y)
            }
            PathSegment::CubicTo(p, q, r) => {
                current = r;
                writeln!(data, "{} {} {} {} {} {} c", p.x, p.y, q.x, q.y, r.x, r.y)
            }
            PathSegment::QuadTo(p, q) => {
                let a = [
                    current.x + (p.x - current.x) * (2.0 / 3.0),
                    current.y + (p.y - current.y) * (2.0 / 3.0),
                ];
                let b = [
                    q.x + (p.x - q.x) * (2.0 / 3.0),
                    q.y + (p.y - q.y) * (2.0 / 3.0),
                ];
                current = q;
                writeln!(
                    data,
                    "{} {} {} {} {} {} c",
                    a[0], a[1], b[0], b[1], q.x, q.y
                )
            }
            PathSegment::Close => {
                current = start;
                writeln!(data, "h")
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::PathBuilder;

    #[test]
    fn export_keeps_vector_geometry_and_both_clip_levels() {
        let rect = Rect::from_xywh(2.0, 3.0, 50.0, 40.0).unwrap();
        let clip = PathBuilder::from_oval(rect).unwrap();
        let mut path = PathBuilder::new();
        path.move_to(0.0, 0.0);
        path.quad_to(25.0, 45.0, 55.0, 10.0);
        let mut page = VectorPage::new([200, 120], 3780);
        page.stroke(
            path.finish().unwrap(),
            [11, 22, 33, 120],
            StrokeStyle {
                width: 2.0,
                dash: vec![4., 2.],
                square: true,
            },
            Some(rect),
        );
        page.fill_clipped(clip.clone(), [1, 2, 3, 255], Some(rect));

        let mut svg = Vec::new();
        page.write_svg(&mut svg, Some(&clip)).unwrap();
        let svg = String::from_utf8(svg).unwrap();
        assert!(svg.contains(r#"clip-path="url(#chart-clip)""#));
        assert_eq!(svg.matches(r#"clip-path="url(#clip-0)""#).count(), 2);
        assert_eq!(svg.matches("<clipPath").count(), 2);
        assert!(svg.contains(r#"stroke-dasharray="8 4""#));
        assert!(svg.contains("Q25 45 55 10"));

        let mut pdf = Vec::new();
        page.write_pdf(&mut pdf, Some(&clip)).unwrap();
        let pdf = String::from_utf8_lossy(&pdf);
        assert!(pdf.contains("/Type /Page "));
        assert!(pdf.contains("2 3 50 40 re W n"));
        assert!(pdf.contains("W n\nq /A120 gs"));
        assert!(pdf.contains("[8 4] 0 d"));
        assert!(!pdf.contains("/Subtype /Image"));
    }
}
