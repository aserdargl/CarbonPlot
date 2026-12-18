use crate::numeric::display_value;

pub struct InspectionPoint<'a> {
    pub series: &'a str,
    pub x_label: &'a str,
    pub x: f64,
    pub y: f64,
    pub raw_y: f64,
    pub share: f64,
    pub error: f64,
    pub samples: i64,
    pub pinned: bool,
}

impl InspectionPoint<'_> {
    pub fn bar_text(&self) -> String {
        let mut value = self.value_text(true);
        if self.samples >= 2 {
            value.push_str(&format!(" (n={})", self.samples));
        }
        if self.share > 0.0 {
            value.push_str(&format!("  ·  Pay %{:.1}", self.share));
        }
        format!(
            "{}{}  ·  {}  →  {value}",
            self.pin(),
            self.series,
            self.x_label
        )
    }

    pub fn hud_text(
        &self,
        language: &str,
        y_label: &str,
        depth: Option<(Option<f64>, bool)>,
    ) -> (String, String, String) {
        if let Some((z, interpolated)) = depth {
            let suffix = match (interpolated, language) {
                (true, "EN") => " · Interpolated",
                (true, _) => " · Ara değer",
                _ => "",
            };
            return (
                format!("{}{}", self.pin(), self.series),
                format!(
                    "X: {}  Y: {}",
                    display_value(self.x, 6),
                    display_value(self.y, 6)
                ),
                format!(
                    "Z: {}{suffix}",
                    z.map_or_else(|| "—".into(), |z| display_value(z, 6))
                ),
            );
        }

        let mut subtitle = if self.share > 0.0 {
            let label = if language == "EN" {
                "Share"
            } else {
                "Seri payı"
            };
            format!("{label}: %{:.1}", self.share)
        } else {
            y_label.into()
        };
        if self.samples >= 2 {
            subtitle = format!("n={}  ·  {subtitle}", self.samples);
        }
        (
            format!("{}{}  ·  {}", self.pin(), self.series, self.x_label),
            self.value_text(false),
            subtitle,
        )
    }

    fn pin(&self) -> &str {
        if self.pinned {
            "📌 "
        } else {
            ""
        }
    }

    fn value_text(&self, inspector: bool) -> String {
        let mut value = display_value(self.y, 6);
        if (!inspector || self.raw_y.is_finite()) && (self.y - self.raw_y).abs() > 1e-6 {
            let raw = display_value(self.raw_y, 5);
            value.push_str(&if inspector {
                format!("% (ham: {raw})")
            } else {
                format!("%  ({raw})")
            });
        }
        if self.samples >= 2 && self.error > 0.0 {
            value.push_str(&format!(" ± {}", display_value(self.error, 4)));
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspection_distinguishes_normalized_bars_and_xyz_cards() {
        let point = InspectionPoint {
            series: "S",
            x_label: "X",
            x: 0.00001,
            y: 10.5,
            raw_y: 1200.0,
            share: 12.25,
            error: 0.125,
            samples: 3,
            pinned: true,
        };
        assert_eq!(
            point.bar_text(),
            "📌 S  ·  X  →  10.5% (ham: 1,200) ± 0.125 (n=3)  ·  Pay %12.2"
        );
        assert_eq!(
            point.hud_text("EN", "value", None),
            (
                "📌 S  ·  X".into(),
                "10.5%  (1,200) ± 0.125".into(),
                "n=3  ·  Share: %12.2".into(),
            )
        );
        assert_eq!(
            point.hud_text("TR", "value", Some((Some(f64::NAN), true))),
            (
                "📌 S".into(),
                "X: 1e-05  Y: 10.5".into(),
                "Z: — · Ara değer".into(),
            )
        );
    }
}
