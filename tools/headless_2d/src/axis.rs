//! Per-axis settings, tick formats and calendar ticks.
use carbonplot_core::main_plot::AxisScale;
use serde::{Deserialize, Deserializer};

/// Tick label text. `Auto` shows as many digits as the ticks need.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TickFormat {
    #[default]
    Auto,
    /// Decimal places.
    Fixed(usize),
    /// Mantissa decimals and a power of ten.
    Scientific(usize),
    /// The value times 100 with this many decimals and a percent sign.
    Percent(usize),
    /// SI prefix such as k, M or µ.
    Si,
}

/// Settings of one axis. Limits and ticks are in data units.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AxisOptions {
    /// `linear`, `log` or `symlog`. A core plot brings its own scales.
    #[serde(deserialize_with = "scale")]
    pub scale: AxisScale,
    pub limits: Option<[f64; 2]>,
    /// Values increase to the left or downward.
    pub invert: bool,
    pub ticks: Option<Vec<f64>>,
    /// Text for each entry of `ticks`.
    pub tick_labels: Option<Vec<String>>,
    pub format: TickFormat,
    /// Text around every number.
    pub prefix: String,
    pub suffix: String,
    /// Values are seconds since 1970-01-01 UTC and ticks follow the calendar.
    pub time: bool,
    /// Counterclockwise degrees of the X tick labels, from 0 to 90.
    pub rotation: f32,
    /// Names at 0, 1, 2 and so on in place of numbers.
    pub categories: Option<Vec<String>>,
}

fn scale<'de, D: Deserializer<'de>>(input: D) -> Result<AxisScale, D::Error> {
    let name = String::deserialize(input)?;
    parse_scale(&name).map_err(serde::de::Error::custom)
}

pub fn parse_scale(name: &str) -> Result<AxisScale, String> {
    match name {
        "linear" => Ok(AxisScale::Linear),
        "log" => Ok(AxisScale::Log10),
        "symlog" => Ok(AxisScale::SymLog(1.0)),
        _ => Err(format!("Unknown axis scale {name:?}")),
    }
}

impl AxisOptions {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if let Some([low, high]) = self.limits {
            if !(self.scale.accepts(low) && self.scale.accepts(high) && low < high) {
                return Err("Axis limits must be increasing and lie on the axis scale");
            }
        }
        if !(0. ..=90.).contains(&self.rotation) {
            return Err("Expected a tick label rotation from 0 to 90 degrees");
        }
        match (&self.ticks, &self.tick_labels) {
            (None, Some(_)) => Err("Tick labels need tick positions"),
            (Some(ticks), Some(labels)) if ticks.len() != labels.len() => {
                Err("Expected one label per tick")
            }
            _ => Ok(()),
        }
    }

    /// Whether labels come from the values and not from the automatic text.
    pub(crate) fn formats(&self) -> bool {
        self.format != TickFormat::Auto || !self.prefix.is_empty() || !self.suffix.is_empty()
    }

    pub(crate) fn format(&self, value: f64, automatic: String) -> String {
        let text = match self.format {
            TickFormat::Auto => automatic,
            TickFormat::Fixed(digits) => format!("{value:.digits$}"),
            TickFormat::Percent(digits) => format!("{:.digits$}%", value * 100.),
            TickFormat::Scientific(digits) => {
                let text = format!("{value:.digits$e}");
                match text.split_once('e') {
                    Some((mantissa, exponent)) => format!("${mantissa}\\times10^{{{exponent}}}$"),
                    None => text,
                }
            }
            TickFormat::Si => si(value),
        };
        format!("{}{text}{}", self.prefix, self.suffix)
    }
}

/// `value` with three significant digits and an SI prefix.
pub fn si(value: f64) -> String {
    const PREFIXES: [&str; 17] = [
        "y", "z", "a", "f", "p", "n", "µ", "m", "", "k", "M", "G", "T", "P", "E", "Z", "Y",
    ];
    if value == 0. || !value.is_finite() {
        return format!("{value}");
    }
    let mut group = (value.abs().log10() / 3. + 1e-12).floor().clamp(-8., 8.) as i32;
    let mut scaled = value / 1000_f64.powi(group);
    if scaled.abs() >= 999.5 && group < 8 {
        group += 1;
        scaled /= 1000.;
    }
    let digits = (2 - scaled.abs().log10().floor() as i32).max(0) as usize;
    let mut text = format!("{scaled:.digits$}");
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    format!("{text}{}", PREFIXES[(group + 8) as usize])
}

/// Year, month and day of a day count since 1970-01-01.
pub(crate) fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// Day count since 1970-01-01.
pub(crate) fn days(year: i64, month: u32, day: u32) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

const DAY: f64 = 86_400.;

/// Calendar ticks in seconds with ISO 8601 labels. Views shorter than ten
/// seconds return `None` and use numeric ticks.
pub(crate) fn time_ticks(low: f64, high: f64, pixels: f64) -> Option<(Vec<f64>, Vec<String>)> {
    let span = high - low;
    // Years outside this range have no four digit form.
    if span < 10. || low < -62_135_596_800. || high > 253_402_300_800. {
        return None;
    }
    let target = span / (pixels / 95.).clamp(2., 12.);
    let steps = [
        1.,
        2.,
        5.,
        10.,
        15.,
        30.,
        60.,
        120.,
        300.,
        600.,
        900.,
        1800.,
        3600.,
        7200.,
        10_800.,
        21_600.,
        43_200.,
        DAY,
        2. * DAY,
        7. * DAY,
        14. * DAY,
    ];
    if let Some(step) = steps.into_iter().find(|step| *step >= target) {
        // Weeks start on Monday. 1970-01-05 was the first one.
        let origin = if step >= 7. * DAY { 4. * DAY } else { 0. };
        let first = ((low - origin) / step).ceil();
        let ticks = (0..).map(|i| origin + (first + f64::from(i)) * step);
        let ticks: Vec<_> = ticks.take_while(|t| *t <= high).collect();
        let days_shown = span > DAY;
        let label = |&t: &f64| {
            let day = (t / DAY).floor();
            let (year, month, date) = civil(day as i64);
            let seconds = (t - day * DAY).round() as u32;
            let clock = format!("{:02}:{:02}", seconds / 3600, seconds / 60 % 60);
            if step >= DAY {
                format!("{year:04}-{month:02}-{date:02}")
            } else if step < 60. {
                format!("{clock}:{:02}", seconds % 60)
            } else if days_shown {
                format!("{month:02}-{date:02} {clock}")
            } else {
                clock
            }
        };
        let labels = ticks.iter().map(label).collect();
        return Some((ticks, labels));
    }
    let month_length = 30.44 * DAY;
    let months = [1, 2, 3, 6].into_iter();
    let years = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000].map(|y| y * 12);
    let step = months
        .chain(years)
        .find(|m| *m as f64 * month_length >= target)
        .unwrap_or(12_000);
    let (year, month, _) = civil((low / DAY).floor() as i64);
    let start = (year * 12 + i64::from(month) - 1).div_euclid(step) * step;
    let mut ticks = Vec::new();
    let mut labels = Vec::new();
    for index in (0..).map(|i| start + i * step) {
        let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
        let tick = days(year, month, 1) as f64 * DAY;
        if tick > high {
            break;
        }
        if tick >= low {
            ticks.push(tick);
            labels.push(if step >= 12 {
                format!("{year:04}")
            } else {
                format!("{year:04}-{month:02}")
            });
        }
    }
    Some((ticks, labels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_round_trips_and_ticks_follow_months() {
        for day in (-800_000..800_000).step_by(997) {
            let (y, m, d) = civil(day);
            assert_eq!(days(y, m, d), day);
        }
        assert_eq!(civil(days(2024, 2, 29) + 1), (2024, 3, 1));
        let start = days(2025, 11, 20) as f64 * DAY;
        let (ticks, labels) = time_ticks(start, start + 200. * DAY, 700.).unwrap();
        assert_eq!(labels[..2], ["2025-12", "2026-01"]);
        assert_eq!(ticks[1] / DAY, days(2026, 1, 1) as f64);
        let (_, labels) = time_ticks(start, start + 5400., 700.).unwrap();
        assert_eq!(labels[..2], ["00:00", "00:15"]);
        let (_, labels) = time_ticks(start, start + 3e9, 700.).unwrap();
        assert!(labels.iter().all(|l| l.len() == 4));
        assert!(time_ticks(0., 1., 700.).is_none());
    }

    #[test]
    fn formats_cover_prefixes_and_exponents() {
        let shown = [0., 1500., -2.5e-6, 999_999., 47., 1e30].map(si);
        assert_eq!(shown, ["0", "1.5k", "-2.5µ", "1M", "47", "1000000Y"]);
        let axis = |format| AxisOptions {
            format,
            suffix: " V".into(),
            ..Default::default()
        };
        let text = |format, v| axis(format).format(v, "auto".into());
        assert_eq!(text(TickFormat::Auto, 1.), "auto V");
        assert_eq!(text(TickFormat::Percent(1), 0.125), "12.5% V");
        assert_eq!(
            text(TickFormat::Scientific(1), 25_000.),
            "$2.5\\times10^{4}$ V"
        );
    }
}
