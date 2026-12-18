//! Choose exact raster paths without depending on Qt paint objects.

pub fn minimum_points(exporting: bool) -> usize {
    if exporting {
        250_000
    } else {
        100_000
    }
}

pub struct MainLinePolicy {
    counts: Vec<usize>,
    minimum: usize,
    raster: bool,
}

impl MainLinePolicy {
    pub fn new(counts: Vec<usize>, exporting: bool, raster: bool) -> Self {
        Self {
            counts,
            minimum: minimum_points(exporting),
            raster,
        }
    }

    pub fn dense_batch(&self, paths: &[(usize, String)]) -> bool {
        self.raster
            && !paths.is_empty()
            && self
                .counts
                .iter()
                .fold(0usize, |total, &count| total.saturating_add(count))
                >= self.minimum
            && paths
                .iter()
                .all(|(series, role)| role == "line" && *series < self.counts.len())
    }

    pub fn clip_margin(
        &self,
        role: &str,
        solid: bool,
        color_count: usize,
        width: f64,
        miter_limit: f64,
    ) -> Option<f64> {
        // Dashed and multicolor paths retain the complete original dash phase.
        (self.raster && role == "line" && solid && color_count <= 1)
            .then(|| (width * miter_limit.max(2.) * 2. + 4.).max(8.))
    }

    pub fn native_dash(
        &self,
        series: usize,
        role: &str,
        image: bool,
        cosmetic: bool,
        device_width: f64,
        has_dash: bool,
    ) -> bool {
        self.raster
            && role == "line"
            && image
            && (cosmetic || device_width > 1.)
            && has_dash
            && self
                .counts
                .get(series)
                .is_some_and(|&count| count >= self.minimum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_and_export_thresholds_keep_exact_strokes() {
        let screen = MainLinePolicy::new(vec![50_000, 50_000], false, true);
        let paths = [(0, "line".into()), (1, "line".into())];
        assert!(screen.dense_batch(&paths));
        assert!(!screen.native_dash(0, "line", true, true, 1., true));
        assert_eq!(screen.clip_margin("line", true, 1, 3., 3.), Some(22.));
        assert_eq!(screen.clip_margin("line", true, 2, 3., 3.), None);
        let export = MainLinePolicy::new(vec![249_999, 250_000], true, true);
        assert!(!export.native_dash(0, "line", true, false, 2., true));
        assert!(export.native_dash(1, "line", true, false, 2., true));
        assert!(!export.native_dash(1, "line", false, true, 1., true));
    }
}
