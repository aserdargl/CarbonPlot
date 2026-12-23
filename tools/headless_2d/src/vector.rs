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
    stroke: Option<(f64, Option<[f64; 2]>)>,
    clip: Option<Rect>,
    markers: Option<Markers>,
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
        });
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
        });
    }

    pub fn stroke(
        &mut self,
        path: Path,
        color: Color,
        width: f64,
        dash: Option<[f64; 2]>,
        clip: Option<Rect>,
    ) {
        self.shapes.push(Shape {
            path,
            color,
            stroke: Some((width, dash)),
            clip,
            markers: None,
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
            if let Some((width, dash)) = shape.stroke {
                write!(
                    output,
                    r##" fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-opacity="{alpha}" stroke-width="{width}" stroke-linecap="square" stroke-linejoin="bevel""##
                )?;
                if let Some([on, off]) = dash {
                    write!(
                        output,
                        r#" stroke-dasharray="{} {}""#,
                        on * width,
                        off * width
                    )?;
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
            let stroke = shape.stroke;
            if let Some((width, dash)) = stroke {
                let _ = writeln!(stream, "{r} {g} {b} RG {width} w 2 J 2 j");
                if let Some([on, off]) = dash {
                    let _ = writeln!(stream, "[{} {}] 0 d", on * width, off * width);
                }
            } else {
                let _ = writeln!(stream, "{r} {g} {b} rg");
            }
            pdf_path(&mut stream, &shape.path);
            stream.push_str(if stroke.is_some() { "S Q\n" } else { "f Q\n" });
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
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << {states} /XObject << {names}>> >> /Contents 4 0 R >>",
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
            2.0,
            Some([4., 2.]),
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
