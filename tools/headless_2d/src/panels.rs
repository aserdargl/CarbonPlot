//! Several charts on one page.
use crate::{layer::Rgba, vector::VectorPage, Chart};
use std::io::{self, Write};
use tiny_skia::{PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

/// Charts at fixed places on a page. Later ones cover earlier ones.
pub struct Panels<'a> {
    /// Each chart with its left, top, width and height in logical pixels.
    charts: Vec<(Chart<'a>, [u32; 4])>,
    size: [u32; 2],
    background: Rgba,
    dots_per_meter: u32,
}

impl<'a> Panels<'a> {
    /// Equal cells filled left to right, then top to bottom.
    pub fn new(
        charts: Vec<Chart<'a>>,
        columns: usize,
        [width, height]: [u32; 2],
    ) -> Result<Self, &'static str> {
        if charts.is_empty() {
            return Err("Expected at least one panel");
        }
        if columns == 0 || columns > charts.len() {
            return Err("Expected between one column and one per panel");
        }
        let rows = charts.len().div_ceil(columns);
        let [w, h] = [width / columns as u32, height / rows as u32];
        let place = |(index, chart)| {
            let [column, row] = [index % columns, index / columns].map(|v| v as u32);
            (chart, [column * w, row * h, w, h])
        };
        let charts = charts.into_iter().enumerate().map(place).collect();
        Self::placed(charts, [width, height], [255; 4])
    }

    /// Resize every chart to its left, top, width and height.
    pub fn placed(
        mut charts: Vec<(Chart<'a>, [u32; 4])>,
        size: [u32; 2],
        background: Rgba,
    ) -> Result<Self, &'static str> {
        let first = charts.first().ok_or("Expected at least one panel")?;
        let dots_per_meter = first.0.dots_per_meter();
        for (chart, [x, y, width, height]) in &mut charts {
            if chart.dots_per_meter() != dots_per_meter {
                return Err("Panels need one output density");
            }
            let end = [x.saturating_add(*width), y.saturating_add(*height)];
            if end[0] > size[0] || end[1] > size[1] {
                return Err("Expected panels inside the page");
            }
            chart.resize(*width, *height)?;
        }
        Ok(Self {
            charts,
            size,
            background,
            dots_per_meter,
        })
    }

    /// The charts with their left, top, width and height.
    pub fn charts(&self) -> &[(Chart<'a>, [u32; 4])] {
        &self.charts
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Render at `scale` device pixels per logical pixel.
    pub fn render(&self, scale: f32) -> Result<Pixmap, &'static str> {
        self.render_views(scale, &[])
    }

    /// Render with a pan or zoom per chart. Charts without one show their own
    /// bounds.
    pub fn render_views(
        &self,
        scale: f32,
        views: &[Option<[f64; 4]>],
    ) -> Result<Pixmap, &'static str> {
        let [width, height] = self.size.map(|v| (v as f32 * scale).ceil());
        if !scale.is_finite()
            || scale <= 0.
            || width > 32768.
            || height > 32768.
            || f64::from(width) * f64::from(height) > 268_435_456.
        {
            return Err("Invalid device scale or output dimensions");
        }
        let mut page =
            Pixmap::new(width as u32, height as u32).ok_or("Invalid output dimensions")?;
        let [r, g, b, a] = self.background;
        page.fill(tiny_skia::Color::from_rgba8(r, g, b, a));
        for (index, (chart, [x, y, ..])) in self.charts.iter().enumerate() {
            let view = views.get(index).copied().flatten();
            let panel = chart.render_scaled(view, scale)?;
            let [x, y] = [*x, *y].map(|v| (v as f32 * scale).round() as i32);
            page.draw_pixmap(
                x,
                y,
                panel.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        Ok(page)
    }

    fn page(&self) -> io::Result<VectorPage> {
        let mut page = VectorPage::new(self.size, self.dots_per_meter);
        if self.background != [255; 4] {
            let [width, height] = self.size.map(|v| v as f32);
            if let Some(rect) = Rect::from_xywh(0., 0., width, height) {
                let [r, g, b, a] = self.background;
                page.fill(PathBuilder::from_rect(rect), [r, g, b, a]);
            }
        }
        for (chart, [x, y, ..]) in &self.charts {
            page.append(chart.vector_page(None)?, [*x as f32, *y as f32])
                .ok_or_else(|| io::Error::other("Invalid panel position"))?;
        }
        Ok(page)
    }

    pub fn write_svg(&self, output: &mut impl Write) -> io::Result<()> {
        self.page()?.write_svg(output, None)
    }

    pub fn write_pdf(&self, output: &mut impl Write) -> io::Result<()> {
        self.page()?.write_pdf(output, None)
    }
}
