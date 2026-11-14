// Preserve source catalog initialization.
#![allow(clippy::missing_const_for_thread_local)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/graphcalc_worksheet/units.rs:7-744
// Only the temperature parser dependency closure; unrelated worksheet API omitted.
// Source file SHA-256: 03ef48dd36549962ebb9121b47b0f8ed48f0215c78b386f7a420b91abc6aeb68
use std::cell::RefCell;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, String>;

pub(crate) type CatalogRecord = (String, String, f64, f64, Vec<String>);

fn normalized_unit(text: &str) -> String {
    let mut result = String::new();
    let mut exponent = false;
    let input = text.replace("**", "^");
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        let raised = match ch {
            '⁰' => Some('0'),
            '¹' => Some('1'),
            '²' => Some('2'),
            '³' => Some('3'),
            '⁴' => Some('4'),
            '⁵' => Some('5'),
            '⁶' => Some('6'),
            '⁷' => Some('7'),
            '⁸' => Some('8'),
            '⁹' => Some('9'),
            '⁻' => Some('-'),
            '⁺' => Some('+'),
            _ => None,
        };
        if let Some(digit) = raised {
            if !exponent {
                result.push('^');
            }
            result.push(digit);
            exponent = true;
        } else {
            exponent = false;
            match ch {
                'µ' | 'μ' => result.push('u'),
                'Ω' => result.push('Ω'),
                '·' | '⋅' | '×' | '.' => result.push('*'),
                ch if ch.is_whitespace() => {
                    while chars.peek().is_some_and(|next| next.is_whitespace()) {
                        chars.next();
                    }
                    let left = result
                        .chars()
                        .last()
                        .is_some_and(|previous| previous.is_alphanumeric() || previous == ')');
                    let right = chars
                        .peek()
                        .is_some_and(|next| next.is_alphabetic() || *next == '(');
                    if left && right {
                        result.push('*');
                    }
                }
                _ => result.push(ch),
            }
        }
    }
    result
}
thread_local! {
    static CATALOG: RefCell<BTreeMap<String, CatalogRecord>> = RefCell::new(BTreeMap::new());
    static RESOLVING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn catalog_unit(text: &str) -> Option<Result<Unit>> {
    let record = CATALOG.with(|catalog| catalog.borrow().get(text).cloned())?;
    let (symbol, base, factor, offset, _) = record;
    // Canonical base entries describe themselves; parse their physical dimensions.
    if symbol == base && factor == 1.0 && offset == 0.0 {
        return None;
    }
    let cycle = RESOLVING.with(|stack| {
        let stack = stack.borrow();
        stack.len() >= 32 || stack.contains(&symbol)
    });
    if cycle {
        return Some(Err(format!("Cyclic unit definition: {symbol}")));
    }
    RESOLVING.with(|stack| stack.borrow_mut().push(symbol.clone()));
    let result = (|| {
        if !factor.is_finite() || factor <= 0.0 || !offset.is_finite() {
            return Err(format!("Invalid conversion parameters: {symbol}"));
        }
        let mut unit = Unit::parse(&base)?;
        unit.offset += offset * unit.scale;
        unit.scale *= factor;
        if !unit.scale.is_finite() || unit.scale <= 0.0 || !unit.offset.is_finite() {
            return Err(format!(
                "Unit conversion exceeds the supported range: {symbol}"
            ));
        }
        unit.label = text.to_owned();
        Ok(unit)
    })();
    RESOLVING.with(|stack| {
        stack.borrow_mut().pop();
    });
    Some(result)
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Unit {
    pub label: String,
    pub scale: f64,
    dimensions: BTreeMap<String, i16>,
    offset: f64,
}

impl Unit {
    pub fn one() -> Self {
        Self {
            label: String::new(),
            scale: 1.0,
            dimensions: BTreeMap::new(),
            offset: 0.0,
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim();
        if text.len() > 80 {
            return Err("A unit label can contain at most 80 bytes.".into());
        }
        if matches!(text, "" | "1" | "-" | "—" | "Unitless" | "dimensionless") {
            return Ok(Self::one());
        }
        if let Some(unit) = catalog_unit(text) {
            return unit;
        }
        // Exact project declarations win; built-in spelling aliases are resolved
        // here so import, GraphCalc and CarbonPlot share the same interpretation.
        let alias = match text {
            "deg C" | "degC" | "degree Celsius" | "degrees Celsius" | "Celsius" | "celsius" => {
                Some("°C")
            }
            "deg F" | "degF" | "degree Fahrenheit" | "degrees Fahrenheit" | "Fahrenheit"
            | "fahrenheit" => Some("°F"),
            "kelvin" | "Kelvin" => Some("K"),
            "per-cent" | "percent" | "per cent" | "％" => Some("%"),
            "degree" | "degrees" => Some("deg"),
            "ohms" | "Ohm" => Some("Ω"),
            "dB" | "dBm" | "dBW" | "decibel" | "decibels" => return Err(unknown_unit_error(text)),
            _ => None,
        };
        if let Some(alias) = alias {
            return Self::parse(alias);
        }
        if let Some((scale, offset)) = temperature_offset(text) {
            let mut unit = Self::factor("K")?;
            unit.label = text.to_owned();
            unit.scale = scale;
            unit.offset = offset;
            return Ok(unit);
        }
        let normalized = normalized_unit(text);
        let mut unit = Self::one();
        let mut divide = false;
        let mut remaining = normalized.as_str();
        while !remaining.is_empty() {
            let mut depth = 0_i32;
            let mut end = remaining.len();
            for (index, ch) in remaining.char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    '*' | '/' if depth == 0 => {
                        end = index;
                        break;
                    }
                    _ => {}
                }
                if depth < 0 {
                    return Err("Unbalanced unit parentheses.".into());
                }
            }
            if depth != 0 {
                return Err("Unbalanced unit parentheses.".into());
            }
            let factor = Self::factor(&remaining[..end])?;
            unit = unit.combine(&factor, divide)?;
            if end == remaining.len() {
                break;
            }
            divide = remaining.as_bytes()[end] == b'/';
            remaining = &remaining[end + 1..];
            if remaining.is_empty() {
                return Err("Finish the compound unit.".into());
            }
        }
        unit.label = text.to_owned();
        Ok(unit)
    }

    fn factor(text: &str) -> Result<Self> {
        if let Some(unit) = catalog_unit(text) {
            return unit;
        }
        if text.starts_with('(') {
            let mut depth = 0;
            for (index, ch) in text.char_indices() {
                if ch == '(' {
                    depth += 1;
                }
                if ch == ')' {
                    depth -= 1;
                }
                if depth == 0 {
                    let unit = Self::parse(&text[1..index])?;
                    let tail = &text[index + 1..];
                    return if tail.is_empty() {
                        Ok(unit)
                    } else {
                        let exponent = tail
                            .strip_prefix('^')
                            .ok_or("Finish the unit exponent.")?
                            .parse::<i16>()
                            .map_err(|_| "Use an integer unit exponent.")?;
                        unit.power(exponent)
                    };
                }
            }
            return Err("Unbalanced unit parentheses.".into());
        }
        let (symbol, exponent) = match text.split_once('^') {
            Some((symbol, exponent)) => {
                let exponent = exponent
                    .parse::<i16>()
                    .map_err(|_| "Use an integer unit exponent.")?;
                (symbol, exponent)
            }
            None => (text, 1),
        };
        if symbol.is_empty() || symbol.contains(['(', ')', '^']) {
            return Err("Use unit symbols separated by '*' or '/'.".into());
        }
        if temperature_offset(symbol).is_some() {
            return Err(OFFSET_UNIT_ERROR.into());
        }
        let mut unit = if let Some(unit) = catalog_unit(symbol) {
            unit?
        } else {
            match named(symbol) {
                Some((scale, dimensions)) => Self {
                    label: symbol.to_owned(),
                    scale,
                    offset: 0.0,
                    dimensions: dimensions
                        .iter()
                        .map(|(name, power)| (name.to_string(), *power))
                        .collect(),
                },
                None => return Err(unknown_unit_error(symbol)),
            }
        };
        if exponent != 1 {
            unit = unit.power(exponent)?;
        }
        Ok(unit)
    }

    pub fn to_base(&self, value: f64) -> f64 {
        value.mul_add(self.scale, self.offset)
    }

    pub fn require_linear(&self) -> Result<()> {
        if self.offset != 0.0 {
            return Err(OFFSET_UNIT_ERROR.into());
        }
        Ok(())
    }

    pub fn require(&self, other: &Self) -> Result<()> {
        if self.dimensions == other.dimensions {
            return Ok(());
        }
        Err(format!(
            "Incompatible units: '{}' and '{}'.",
            self.name(),
            other.name()
        ))
    }

    pub fn combine(&self, other: &Self, divide: bool) -> Result<Self> {
        self.require_linear()?;
        other.require_linear()?;
        let sign = if divide { -1 } else { 1 };
        let mut dimensions = self.dimensions.clone();
        for (name, power) in &other.dimensions {
            let value = dimensions.entry(name.clone()).or_default();
            *value = dimension_power(i32::from(*value) + sign * i32::from(*power))?;
        }
        dimensions.retain(|_, power| *power != 0);
        let scale = if divide {
            self.scale / other.scale
        } else {
            self.scale * other.scale
        };
        if self.label.is_empty() && !divide {
            return Ok(other.clone());
        }
        if other.label.is_empty() {
            return Ok(self.clone());
        }
        let label = if divide {
            format!("{}/{}", self.name(), grouped(&other.label))
        } else {
            format!("{}·{}", grouped(&self.label), grouped(&other.label))
        };
        Self::checked(label, scale, dimensions)
    }

    pub fn power(&self, exponent: i16) -> Result<Self> {
        self.require_linear()?;
        if exponent == 0 || self.label.is_empty() {
            return Ok(Self::one());
        }
        if exponent == 1 {
            return Ok(self.clone());
        }
        let dimensions = self
            .dimensions
            .iter()
            .map(|(name, power)| {
                Ok((
                    name.clone(),
                    dimension_power(i32::from(*power) * i32::from(exponent))?,
                ))
            })
            .collect::<Result<_>>()?;
        Self::checked(
            format!("{}^{exponent}", grouped(&self.label)),
            self.scale.powi(i32::from(exponent)),
            dimensions,
        )
    }

    fn checked(label: String, scale: f64, dimensions: BTreeMap<String, i16>) -> Result<Self> {
        if !scale.is_finite() || scale <= 0.0 || label.len() > 256 {
            return Err("The compound unit exceeds the supported range.".into());
        }
        Ok(Self {
            label,
            scale,
            offset: 0.0,
            dimensions,
        })
    }

    fn name(&self) -> &str {
        if self.label.is_empty() {
            "1"
        } else {
            &self.label
        }
    }
}

fn unknown_unit_error(symbol: &str) -> String {
    if matches!(symbol, "dB" | "dBm" | "dBW" | "decibel" | "decibels") {
        format!("Unsupported logarithmic unit '{symbol}': a decibel conversion requires an explicit reference quantity and convention.")
    } else {
        format!("Unrecognized unit '{symbol}'. Correct the unit in the graph, input or formula before calculating.")
    }
}

fn dimension_power(value: i32) -> Result<i16> {
    if !(-64..=64).contains(&value) {
        return Err("The unit exponent exceeds the supported range.".into());
    }
    Ok(value as i16)
}

fn grouped(text: &str) -> String {
    if text.contains(['/', '·', '*', '^']) {
        format!("({text})")
    } else {
        text.to_owned()
    }
}

type Dimension = &'static [(&'static str, i16)];
const LENGTH: Dimension = &[("m", 1)];
const MASS: Dimension = &[("kg", 1)];
const TIME: Dimension = &[("s", 1)];
const FORCE: Dimension = &[("kg", 1), ("m", 1), ("s", -2)];
const PRESSURE: Dimension = &[("kg", 1), ("m", -1), ("s", -2)];
const ENERGY: Dimension = &[("kg", 1), ("m", 2), ("s", -2)];
const POWER: Dimension = &[("kg", 1), ("m", 2), ("s", -3)];
const FREQUENCY: Dimension = &[("s", -1)];
const TEMPERATURE: Dimension = &[("K", 1)];
const CURRENT: Dimension = &[("A", 1)];
const AMOUNT: Dimension = &[("mol", 1)];
const LUMINOUS_INTENSITY: Dimension = &[("cd", 1)];
const CHARGE: Dimension = &[("A", 1), ("s", 1)];
const VOLTAGE: Dimension = &[("kg", 1), ("m", 2), ("s", -3), ("A", -1)];
const RESISTANCE: Dimension = &[("kg", 1), ("m", 2), ("s", -3), ("A", -2)];
const CONDUCTANCE: Dimension = &[("kg", -1), ("m", -2), ("s", 3), ("A", 2)];
const CAPACITANCE: Dimension = &[("kg", -1), ("m", -2), ("s", 4), ("A", 2)];
const INDUCTANCE: Dimension = &[("kg", 1), ("m", 2), ("s", -2), ("A", -2)];
const MAGNETIC_FLUX: Dimension = &[("kg", 1), ("m", 2), ("s", -2), ("A", -1)];
const FLUX_DENSITY: Dimension = &[("kg", 1), ("s", -2), ("A", -1)];
const ILLUMINANCE: Dimension = &[("cd", 1), ("m", -2)];
const DOSE: Dimension = &[("m", 2), ("s", -2)];
const CATALYTIC_ACTIVITY: Dimension = &[("mol", 1), ("s", -1)];
const VOLUME: Dimension = &[("m", 3)];
const INCH_IN_METERS: f64 = 0.0254;
const POUND_FORCE_IN_NEWTONS: f64 = 4.448_221_615_260_5;
const CELSIUS_ZERO_IN_KELVIN: f64 = 273.15;
const FAHRENHEIT_SCALE: f64 = 5.0 / 9.0;
const OFFSET_UNIT_ERROR: &str =
    "This operation needs units without a temperature offset. Use K for temperature arithmetic or compound units.";

fn temperature_offset(symbol: &str) -> Option<(f64, f64)> {
    match symbol {
        "°C" | "℃" => Some((1.0, CELSIUS_ZERO_IN_KELVIN)),
        "°F" | "℉" => Some((
            FAHRENHEIT_SCALE,
            CELSIUS_ZERO_IN_KELVIN - 32.0 * FAHRENHEIT_SCALE,
        )),
        _ => None,
    }
}

/// Affine map `kelvin = slope * value + offset` of a temperature unit label,
/// resolved through this catalog so no caller needs its own 273.15 or 5/9.
/// An empty label is an untyped value and keeps the historical Kelvin reading.
/// Incompatible dimensions are rejected explicitly instead of being read as Kelvin.
pub(crate) fn temperature_unit_kelvin_affine(label: &str) -> Result<(f64, f64)> {
    let text = label.trim();
    if text.is_empty() {
        return Ok((1.0, 0.0));
    }
    let lowered = text.to_lowercase();
    let canonical = match lowered.as_str() {
        "degc" | "celsius" => "°C",
        "degf" | "fahrenheit" => "°F",
        "kelvin" => "K",
        _ => text,
    };
    let unit = Unit::parse(canonical)?;
    unit.require(&Unit::parse("K")?)?;
    let offset = unit.to_base(0.0);
    let slope = unit.to_base(1.0) - offset;
    if !(slope.is_finite() && slope > 0.0 && offset.is_finite()) {
        return Err(format!("'{text}' is not a usable temperature unit."));
    }
    Ok((slope, offset))
}

fn named(symbol: &str) -> Option<(f64, Dimension)> {
    match symbol {
        "1" => return Some((1.0, &[])),
        "%" => return Some((0.01, &[])),
        "uε" | "microstrain" => return Some((1e-6, &[])),
        "deg" | "°" => return Some((std::f64::consts::PI / 180.0, &[])),
        "ft" => return Some((0.3048, LENGTH)),
        "kg" => return Some((1.0, MASS)),
        "min" => return Some((60.0, TIME)),
        "h" => return Some((3600.0, TIME)),
        "in" => return Some((INCH_IN_METERS, LENGTH)),
        "lbf" => return Some((POUND_FORCE_IN_NEWTONS, FORCE)),
        "psi" => {
            return Some((
                POUND_FORCE_IN_NEWTONS / (INCH_IN_METERS * INCH_IN_METERS),
                PRESSURE,
            ))
        }
        _ => {}
    }
    for (base, scale, dimensions) in [
        ("mol", 1.0, AMOUNT),
        ("cd", 1.0, LUMINOUS_INTENSITY),
        ("A", 1.0, CURRENT),
        ("C", 1.0, CHARGE),
        ("V", 1.0, VOLTAGE),
        ("Ω", 1.0, RESISTANCE),
        ("ohm", 1.0, RESISTANCE),
        ("S", 1.0, CONDUCTANCE),
        ("F", 1.0, CAPACITANCE),
        ("H", 1.0, INDUCTANCE),
        ("Wb", 1.0, MAGNETIC_FLUX),
        ("T", 1.0, FLUX_DENSITY),
        ("lm", 1.0, LUMINOUS_INTENSITY),
        ("lx", 1.0, ILLUMINANCE),
        ("Bq", 1.0, FREQUENCY),
        ("Gy", 1.0, DOSE),
        ("Sv", 1.0, DOSE),
        ("kat", 1.0, CATALYTIC_ACTIVITY),
        ("rad", 1.0, &[]),
        ("sr", 1.0, &[]),
        ("L", 1e-3, VOLUME),
        ("l", 1e-3, VOLUME),
        ("Wh", 3600.0, ENERGY),
        ("eV", 1.602_176_634e-19, ENERGY),
        ("Pa", 1.0, PRESSURE),
        ("bar", 100_000.0, PRESSURE),
        ("K", 1.0, TEMPERATURE),
        ("Hz", 1.0, FREQUENCY),
        ("N", 1.0, FORCE),
        ("J", 1.0, ENERGY),
        ("W", 1.0, POWER),
        ("m", 1.0, LENGTH),
        ("g", 1e-3, MASS),
        ("s", 1.0, TIME),
    ] {
        if let Some(prefix) = symbol.strip_suffix(base).and_then(prefix_scale) {
            return Some((prefix * scale, dimensions));
        }
    }
    None
}

fn prefix_scale(prefix: &str) -> Option<f64> {
    Some(match prefix {
        "T" => 1e12,
        "G" => 1e9,
        "M" => 1e6,
        "k" => 1e3,
        "h" => 1e2,
        "da" => 1e1,
        "" => 1.0,
        "d" => 1e-1,
        "c" => 1e-2,
        "m" => 1e-3,
        "u" => 1e-6,
        "n" => 1e-9,
        "p" => 1e-12,
        "f" => 1e-15,
        "a" => 1e-18,
        "z" => 1e-21,
        "y" => 1e-24,
        "r" => 1e-27,
        "q" => 1e-30,
        "P" => 1e15,
        "E" => 1e18,
        "Z" => 1e21,
        "Y" => 1e24,
        "R" => 1e27,
        "Q" => 1e30,
        _ => return None,
    })
}
