//! WebAssembly interface of interactive charts. `carbonplot.js` wraps it.
//!
//! JavaScript passes buffers from [`cp_alloc`] and handles from [`cp_open`].
//! Functions that return a length leave their text at [`cp_text`].
use carbonplot_headless_2d::{
    spec::PageSpec,
    viewport::{zoom, Drag},
    Panels, SANS,
};
use std::cell::RefCell;

thread_local! {
    static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn say(text: impl Into<Vec<u8>>) -> usize {
    TEXT.with_borrow_mut(|own| {
        *own = text.into();
        own.len()
    })
}

/// A page with a pan or zoom per chart.
pub struct View {
    page: PageSpec,
    panels: Panels<'static>,
    views: Vec<Option<[f64; 4]>>,
    pressed: Option<Press>,
    pixels: Vec<u8>,
    size: [u32; 2],
}

#[derive(Clone, Copy)]
struct Press {
    chart: usize,
    start: [f64; 2],
    drag: Drag,
    /// Azimuth and elevation of a three-dimensional chart.
    camera: Option<[f64; 2]>,
}

fn is_solid(kind: &str) -> bool {
    matches!(
        kind,
        "surface" | "scatter3" | "line3" | "mesh3" | "bar3" | "isosurface"
    )
}

impl View {
    pub fn open(bytes: &[u8]) -> Result<Self, String> {
        let page = match std::str::from_utf8(bytes) {
            // The first byte of the binary form is a length, not a brace.
            Ok(json) if json.trim_start().starts_with('{') => PageSpec::parse(json)?,
            _ => PageSpec::from_bytes(bytes)?,
        };
        let panels = page.prepare(SANS)?;
        Ok(Self {
            views: vec![None; panels.charts().len()],
            page,
            panels,
            pressed: None,
            pixels: Vec::new(),
            size: [0; 2],
        })
    }

    fn rebuild(&mut self) -> Result<(), String> {
        self.panels = self.page.prepare(SANS)?;
        Ok(())
    }

    /// The topmost chart at a position on the page, and the position on it.
    fn chart_at(&self, [x, y]: [f64; 2]) -> Option<(usize, [f64; 2])> {
        let mut charts = self.panels.charts().iter().enumerate().rev();
        charts.find_map(|(i, (_, [left, top, width, height]))| {
            let own = [x - f64::from(*left), y - f64::from(*top)];
            let inside = (0. ..f64::from(*width)).contains(&own[0])
                && (0. ..f64::from(*height)).contains(&own[1]);
            inside.then_some((i, own))
        })
    }

    fn origin(&self, chart: usize) -> [f64; 2] {
        let [left, top, ..] = self.panels.charts()[chart].1;
        [left, top].map(f64::from)
    }

    /// Plot rectangle and visible range of a chart. Inverted axes have a
    /// negative size, which the navigation math follows.
    fn frame(&self, chart: usize) -> Option<([f64; 4], [f64; 4])> {
        let own = &self.panels.charts()[chart].0;
        let plot = own.plot_bounds(self.views[chart]).ok()?;
        Some((plot, own.domain(self.views[chart])))
    }

    pub fn resize(&mut self, size: [u32; 2]) -> Result<(), String> {
        let old = self.page.size.replace(size);
        self.rebuild().inspect_err(|_| self.page.size = old)
    }

    pub fn render(&mut self, scale: f32) -> Result<(), String> {
        let image = self.panels.render_views(scale, &self.views)?;
        self.size = [image.width(), image.height()];
        // The page is opaque, so premultiplied and straight colors agree.
        self.pixels = image.take();
        Ok(())
    }

    /// Zoom around a position. Returns the chart that changed.
    pub fn wheel(&mut self, at: [f64; 2], delta: f64) -> Option<usize> {
        let (chart, own) = self.chart_at(at)?;
        let (plot, domain) = self.frame(chart)?;
        let next = zoom(domain, plot, own, (-delta).clamp(-960., 960.) as i32, 0)?;
        self.views[chart] = Some(next);
        Some(chart)
    }

    pub fn press(&mut self, at: [f64; 2]) -> Option<usize> {
        let (chart, own) = self.chart_at(at)?;
        let (plot, domain) = self.frame(chart)?;
        // Insets follow their chart in the list, so only plain pages turn.
        let spec = self.page.charts.get(chart);
        let plain = self.page.charts.len() == self.panels.charts().len();
        let solid = spec.filter(|s| plain && s.layers.iter().any(|l| is_solid(&l.kind)));
        self.pressed = Some(Press {
            chart,
            start: at,
            drag: Drag::begin(own, domain, plot),
            camera: solid.map(|s| s.camera.unwrap_or([-55., 28.])),
        });
        Some(chart)
    }

    /// Pan, or turn a three-dimensional chart.
    pub fn drag(&mut self, at: [f64; 2]) -> Result<Option<usize>, String> {
        let Some(press) = self.pressed else {
            return Ok(None);
        };
        let moved = [at[0] - press.start[0], at[1] - press.start[1]];
        if let Some([azimuth, elevation]) = press.camera {
            let camera = [
                (azimuth - moved[0] * 0.4).rem_euclid(360.),
                (elevation + moved[1] * 0.4).clamp(-90., 90.),
            ];
            self.page.charts[press.chart].camera = Some(camera);
            self.rebuild()?;
        } else {
            let [x, y] = self.origin(press.chart);
            self.views[press.chart] = Some(press.drag.at([at[0] - x, at[1] - y]));
        }
        Ok(Some(press.chart))
    }

    /// Show the rectangle between two positions.
    pub fn zoom_to(&mut self, from: [f64; 2], to: [f64; 2]) -> Option<usize> {
        let (chart, start) = self.chart_at(from)?;
        let [x, y] = self.origin(chart);
        let end = [to[0] - x, to[1] - y];
        let (plot, domain) = self.frame(chart)?;
        let place = |[px, py]: [f64; 2]| {
            let tx = (px - plot[0]) / plot[2];
            let ty = 1. - (py - plot[1]) / plot[3];
            [
                domain[0] + tx.clamp(0., 1.) * (domain[1] - domain[0]),
                domain[2] + ty.clamp(0., 1.) * (domain[3] - domain[2]),
            ]
        };
        let [a, b] = [place(start), place(end)];
        let next = [
            a[0].min(b[0]),
            a[0].max(b[0]),
            a[1].min(b[1]),
            a[1].max(b[1]),
        ];
        if next[0] == next[1] || next[2] == next[3] {
            return None;
        }
        self.views[chart] = Some(next);
        Some(chart)
    }

    pub fn reset(&mut self) {
        self.views.fill(None);
    }

    pub fn pick(&self, at: [f64; 2]) -> Option<String> {
        let (chart, own) = self.chart_at(at)?;
        let mut pick = self.panels.charts()[chart]
            .0
            .pick(self.views[chart], own, 24.)?;
        let [x, y] = self.origin(chart);
        pick.at = [pick.at[0] + x, pick.at[1] + y];
        let mut text = serde_json::to_value(&pick).ok()?;
        text["chart"] = chart.into();
        Some(text.to_string())
    }

    /// Add samples to a layer. `samples` is JSON such as `{"x": [3], "y": [1]}`.
    pub fn append(
        &mut self,
        chart: usize,
        layer: usize,
        samples: &str,
        limit: Option<usize>,
    ) -> Result<(), String> {
        let samples: std::collections::BTreeMap<String, Vec<Option<f64>>> =
            serde_json::from_str(samples).map_err(|e| e.to_string())?;
        let samples: Vec<(String, Vec<f64>)> = samples
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect()))
            .collect();
        let samples: Vec<_> = samples
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect();
        let charts = self.page.charts.get_mut(chart);
        let layer = charts.and_then(|c| c.layers.get_mut(layer));
        layer
            .ok_or("The page has no such layer")?
            .append(&samples, limit)?;
        self.rebuild()
    }
}

/// Buffer of `length` bytes for [`cp_open`] and [`cp_append`].
#[no_mangle]
pub extern "C" fn cp_alloc(length: usize) -> *mut u8 {
    Box::into_raw(vec![0_u8; length].into_boxed_slice()).cast()
}

/// # Safety
/// `data` and `length` come from one [`cp_alloc`] call that was not freed yet.
#[no_mangle]
pub unsafe extern "C" fn cp_free(data: *mut u8, length: usize) {
    let bytes = std::ptr::slice_from_raw_parts_mut(data, length);
    // SAFETY: Guaranteed by the caller.
    drop(unsafe { Box::from_raw(bytes) });
}

/// Text of the last function that returned a length, or the last error.
#[no_mangle]
pub extern "C" fn cp_text() -> *const u8 {
    TEXT.with_borrow(|text| text.as_ptr())
}

#[no_mangle]
pub extern "C" fn cp_text_length() -> usize {
    TEXT.with_borrow(Vec::len)
}

/// A chart from JSON or its binary form. Null leaves the error as text.
///
/// # Safety
/// `data` points to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn cp_open(data: *const u8, length: usize) -> *mut View {
    // SAFETY: Guaranteed by the caller.
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    match View::open(bytes) {
        Ok(view) => Box::into_raw(Box::new(view)),
        Err(error) => {
            say(error);
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `view` comes from [`cp_open`] and is not used again.
#[no_mangle]
pub unsafe extern "C" fn cp_close(view: *mut View) {
    // SAFETY: Guaranteed by the caller.
    drop(unsafe { Box::from_raw(view) });
}

fn chart_number(result: Result<Option<usize>, String>) -> i32 {
    match result {
        Ok(chart) => chart.map_or(-1, |c| c as i32),
        Err(error) => {
            say(error);
            -2
        }
    }
}

/// Functions on a view. Each caller passes a live handle from [`cp_open`].
macro_rules! export {
    ($($name:ident($view:ident $(, $arg:ident: $kind:ty)*) -> $out:ty $body:block)*) => {$(
        /// # Safety
        /// The view is a live handle from [`cp_open`].
        #[no_mangle]
        pub unsafe extern "C" fn $name($view: *mut View $(, $arg: $kind)*) -> $out {
            // SAFETY: Guaranteed by the caller. JavaScript has one thread.
            let $view = unsafe { &mut *$view };
            $body
        }
    )*};
}

export! {
    // Page size in logical pixels: 0 for the width and 1 for the height.
    cp_page_size(view, axis: usize) -> u32 { view.panels.size()[axis.min(1)] }

    cp_resize(view, width: u32, height: u32) -> i32 {
        chart_number(view.resize([width, height]).map(|()| Some(0)))
    }

    // Straight RGBA pixels, or null with an error text.
    cp_render(view, scale: f32) -> *const u8 {
        match view.render(scale) {
            Ok(()) => view.pixels.as_ptr(),
            Err(error) => {
                say(error);
                std::ptr::null()
            }
        }
    }

    cp_image_size(view, axis: usize) -> u32 { view.size[axis.min(1)] }

    // The following return the number of the changed chart, -1 for none and
    // -2 for an error.
    cp_wheel(view, x: f64, y: f64, delta: f64) -> i32 {
        chart_number(Ok(view.wheel([x, y], delta)))
    }

    cp_press(view, x: f64, y: f64) -> i32 { chart_number(Ok(view.press([x, y]))) }

    cp_drag(view, x: f64, y: f64) -> i32 { chart_number(view.drag([x, y])) }

    cp_release(view) -> i32 {
        view.pressed = None;
        -1
    }

    cp_zoom_to(view, x0: f64, y0: f64, x1: f64, y1: f64) -> i32 {
        chart_number(Ok(view.zoom_to([x0, y0], [x1, y1])))
    }

    cp_reset(view) -> i32 {
        view.reset();
        -1
    }

    // Length of a JSON text about the item under a position, or 0.
    cp_pick(view, x: f64, y: f64) -> usize {
        view.pick([x, y]).map_or(0, say)
    }

    // One edge of the visible range: left, right, bottom, top.
    cp_view_edge(view, chart: usize, edge: usize) -> f64 {
        let charts = view.panels.charts();
        charts.get(chart).map_or(f64::NAN, |(own, _)| {
            own.domain(view.views[chart])[edge.min(3)]
        })
    }

    // Show a range. NaN keeps an edge.
    cp_set_view(view, chart: usize, x0: f64, x1: f64, y0: f64, y1: f64) -> i32 {
        let Some((own, _)) = view.panels.charts().get(chart) else {
            return -1;
        };
        let mut next = own.domain(view.views[chart]);
        for (edge, given) in next.iter_mut().zip([x0, x1, y0, y1]) {
            if given.is_finite() {
                *edge = given;
            }
        }
        if next[0] < next[1] && next[2] < next[3] {
            view.views[chart] = Some(next);
            chart as i32
        } else {
            -1
        }
    }

    // Length of the SVG text of the page with its own ranges.
    cp_svg(view) -> usize {
        let mut svg = Vec::new();
        match view.panels.write_svg(&mut svg) {
            Ok(()) => say(svg),
            Err(_) => 0,
        }
    }
}

/// Add samples to a layer and drop the oldest beyond `limit`, unless it is 0.
///
/// # Safety
/// `view` is a live handle and `data` points to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn cp_append(
    view: *mut View,
    chart: usize,
    layer: usize,
    data: *const u8,
    length: usize,
    limit: usize,
) -> i32 {
    // SAFETY: Guaranteed by the caller.
    let (view, bytes) = unsafe { (&mut *view, std::slice::from_raw_parts(data, length)) };
    let samples = std::str::from_utf8(bytes).map_err(|e| e.to_string());
    let result = samples.and_then(|s| view.append(chart, layer, s, (limit > 0).then_some(limit)));
    chart_number(result.map(|()| Some(chart)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_follows_the_pointer() {
        let json = br#"{"charts":[
            {"layers":[{"kind":"line","x":[0,10],"y":[0,10]}]},
            {"layers":[{"kind":"scatter3","x":[0,1],"y":[0,1],"z":[0,1]}]}],"size":[800,400]}"#;
        let mut view = View::open(json).unwrap();
        assert_eq!(view.wheel([200., 200.], -120.), Some(0));
        let [x0, x1, ..] = view.panels.charts()[0].0.domain(view.views[0]);
        assert!(x0 > 0. && x1 < 10.);
        view.reset();
        assert_eq!(view.zoom_to([150., 100.], [250., 200.]), Some(0));
        assert_eq!(view.press([200., 200.]), Some(0));
        assert_eq!(view.drag([210., 200.]), Ok(Some(0)));
        assert_eq!(view.press([600., 200.]), Some(1));
        assert_eq!(view.drag([650., 200.]), Ok(Some(1)));
        assert_eq!(view.page.charts[1].camera, Some([285., 28.]));
        view.append(0, 0, r#"{"x":[20],"y":[5]}"#, None).unwrap();
        assert!(view.panels.charts()[0].0.domain(None)[1] >= 20.);
        assert!(view.append(3, 0, "{}", None).is_err());
        view.render(1.5).unwrap();
        assert_eq!(view.size, [1200, 600]);
        assert_eq!(view.chart_at([900., 0.]), None);
        assert!(View::open(b"{").is_err());
    }
}
