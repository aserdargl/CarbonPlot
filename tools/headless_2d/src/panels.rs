//! Several charts on one page.
use crate::{vector::VectorPage, Chart};
use std::io::{self, Write};
use tiny_skia::{Pixmap, PixmapPaint, Transform};

/// Equal cells filled left to right, then top to bottom.
pub struct Panels<'a> {
    charts: Vec<Chart<'a>>,
    columns: usize,
    size: [u32; 2],
    dots_per_meter: u32,
}

impl<'a> Panels<'a> {
    /// Resize every chart to its cell of a `width` by `height` page.
    pub fn new(
        mut charts: Vec<Chart<'a>>,
        columns: usize,
        [width, height]: [u32; 2],
    ) -> Result<Self, &'static str> {
        let dots_per_meter = charts
            .first()
            .ok_or("Expected at least one panel")?
            .dots_per_meter();
        if columns == 0 || columns > charts.len() {
            return Err("Expected between one column and one per panel");
        }
        if charts.iter().any(|c| c.dots_per_meter() != dots_per_meter) {
            return Err("Panels need one output density");
        }
        let rows = charts.len().div_ceil(columns);
        for chart in &mut charts {
            chart.resize(width / columns as u32, height / rows as u32)?;
        }
        Ok(Self {
            charts,
            columns,
            size: [width, height],
            dots_per_meter,
        })
    }

    fn cells(&self) -> impl Iterator<Item = (&Chart<'a>, [u32; 2])> {
        let rows = self.charts.len().div_ceil(self.columns);
        let cell = [
            self.size[0] / self.columns as u32,
            self.size[1] / rows as u32,
        ];
        self.charts.iter().enumerate().map(move |(index, chart)| {
            let column = (index % self.columns) as u32;
            let row = (index / self.columns) as u32;
            (chart, [column * cell[0], row * cell[1]])
        })
    }

    /// Render at `scale` device pixels per logical pixel. Unused cells are white.
    pub fn render(&self, scale: f32) -> Result<Pixmap, &'static str> {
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
        page.fill(tiny_skia::Color::WHITE);
        for (chart, offset) in self.cells() {
            let panel = chart.render_scaled(None, scale)?;
            let [x, y] = offset.map(|v| (v as f32 * scale).round() as i32);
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
        for (chart, offset) in self.cells() {
            page.append(chart.vector_page(None)?, offset.map(|v| v as f32))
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
