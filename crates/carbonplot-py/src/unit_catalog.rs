#![allow(dead_code, clippy::missing_const_for_thread_local)]
// Generated from the Datenburg worksheet unit catalog.
// Source SHA-256 (LF): bfbbf0212660dff6c1ae291c1504e38a554c30cf95f455a5ad7670431315797d
//! Physical dimensions and preferred display units for worksheet values.

use std::cell::RefCell;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, String>;

pub(crate) type CatalogRecord = (String, String, f64, f64, Vec<String>);

#[derive(Clone, Copy)]
pub(super) struct FractionalPower {
    numerator: i32,
    denominator: i32,
}

impl FractionalPower {
    pub fn new(numerator: i16, denominator: i16) -> Result<Self> {
        if denominator == 0 {
            return Err("A fractional power cannot have a zero denominator.".into());
        }
        let numerator = i32::from(numerator) * i32::from(denominator.signum());
        let denominator = i32::from(denominator).abs();
        let (mut a, mut b) = (numerator.abs(), denominator);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        Ok(Self {
            numerator: numerator / a,
            denominator: denominator / a,
        })
    }

    pub fn apply(self, value: f64) -> Result<f64> {
        if value == 0.0 && self.numerator < 0 {
            return Err("A zero value cannot have a negative power.".into());
        }
        if self.denominator == 1 {
            return Ok(value.powi(self.numerator));
        }
        if value < 0.0 && self.denominator % 2 == 0 {
            return Err("A negative value cannot have an even real root.".into());
        }
        let magnitude = value
            .abs()
            .powf(f64::from(self.numerator) / f64::from(self.denominator));
        Ok(if value < 0.0 && self.numerator % 2 != 0 {
            -magnitude
        } else {
            magnitude
        })
    }
}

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

pub(crate) struct CatalogScope(BTreeMap<String, CatalogRecord>);
impl CatalogScope {
    pub fn new(records: Vec<CatalogRecord>) -> Self {
        let mut catalog = BTreeMap::new();
        for record in &records {
            catalog.insert(record.0.clone(), record.clone());
        }
        for record in &records {
            for alias in &record.4 {
                catalog
                    .entry(alias.clone())
                    .or_insert_with(|| record.clone());
            }
        }
        for record in &records {
            for name in std::iter::once(&record.0).chain(record.4.iter()) {
                let normalized = normalized_unit(name);
                catalog.entry(normalized).or_insert_with(|| record.clone());
            }
        }
        Self(CATALOG.with(|current| current.replace(catalog)))
    }
}
impl Drop for CatalogScope {
    fn drop(&mut self) {
        CATALOG.with(|current| {
            current.replace(std::mem::take(&mut self.0));
        });
    }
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

pub(super) fn conversion(source: &str, target: &str) -> Result<(f64, f64)> {
    let before = Unit::parse(source)?;
    let after = Unit::parse(target)?;
    before.require(&after)?;
    let factor = before.scale / after.scale;
    let offset = (before.offset - after.offset) / after.scale;
    if !factor.is_finite() || factor <= 0.0 || !offset.is_finite() {
        return Err("Unit conversion exceeds the supported range.".into());
    }
    Ok((factor, offset))
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Unit {
    pub label: String,
    pub scale: f64,
    dimensions: BTreeMap<String, i16>,
    offset: f64,
}

impl Unit {
    pub fn definition(&self) -> (String, f64, f64) {
        let base = self.dimensions.iter().map(|(name, power)| {
            if *power == 1 { name.clone() } else { format!("{name}**{power}") }
        }).collect::<Vec<_>>().join(" * ");
        (if base.is_empty() { "1".into() } else { base }, self.scale, self.offset)
    }
    pub fn one() -> Self {
        Self {
            label: String::new(),
            scale: 1.0,
            dimensions: BTreeMap::new(),
            offset: 0.0,
        }
    }

    pub fn radian() -> Self {
        Self {
            label: "rad".into(),
            ..Self::one()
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
            "deg C" | "degC" | "degree Celsius" | "degrees Celsius" | "Celsius" | "celsius" => Some("°C"),
            "deg F" | "degF" | "degree Fahrenheit" | "degrees Fahrenheit" | "Fahrenheit" | "fahrenheit" => Some("°F"),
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
                            .ok_or("Finish the unit exponent.")?;
                        unit.raised(exponent)
                    };
                }
            }
            return Err("Unbalanced unit parentheses.".into());
        }
        let (symbol, exponent) = text.split_once('^').unwrap_or((text, "1"));
        if symbol.is_empty() || symbol.contains(['(', ')', '^']) {
            return Err("Use unit symbols separated by '*' or '/'.".into());
        }
        if temperature_offset(symbol).is_some() {
            return Err(OFFSET_UNIT_ERROR.into());
        }
        let unit = if let Some(unit) = catalog_unit(symbol) {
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
        if exponent == "1" {
            return Ok(unit);
        }
        unit.raised(exponent)
    }

    fn raised(&self, exponent: &str) -> Result<Self> {
        if let Some((numerator, denominator)) = exponent
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'))
            .and_then(|text| text.split_once('/'))
        {
            let error = "Use integer terms in a unit exponent such as ^(1/2).";
            let numerator = numerator.parse::<i16>().map_err(|_| error)?;
            let denominator = denominator.parse::<i16>().map_err(|_| error)?;
            return self.fractional_power(FractionalPower::new(numerator, denominator)?);
        }
        self.power(
            exponent
                .parse::<i16>()
                .map_err(|_| "Use an integer or explicit fractional unit exponent.")?,
        )
    }

    pub fn to_base(&self, value: f64) -> f64 {
        value.mul_add(self.scale, self.offset)
    }

    pub fn display(&self, value: f64) -> f64 {
        (value - self.offset) / self.scale
    }

    pub fn require_linear(&self) -> Result<()> {
        if self.offset != 0.0 {
            return Err(OFFSET_UNIT_ERROR.into());
        }
        Ok(())
    }

    pub fn difference(&self) -> Self {
        if self.offset == 0.0 {
            return self.clone();
        }
        Self {
            label: "K".into(),
            scale: 1.0,
            offset: 0.0,
            dimensions: self.dimensions.clone(),
        }
    }

    pub fn additive(&self, other: &Self, subtract: bool) -> Result<Self> {
        self.require(other)?;
        if subtract && (self.offset != 0.0 || other.offset != 0.0) {
            return Ok(self.difference());
        }
        self.require_linear()?;
        other.require_linear()?;
        Ok(self.clone())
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

    pub fn dimensionless(&self) -> bool {
        self.dimensions.is_empty()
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

    pub fn fractional_power(&self, power: FractionalPower) -> Result<Self> {
        self.require_linear()?;
        if power.denominator == 1 {
            let exponent = i16::try_from(power.numerator)
                .map_err(|_| "The unit exponent exceeds the supported range.")?;
            return self.power(exponent);
        }
        if self.label.is_empty() {
            return Ok(Self::one());
        }
        let (numerator, denominator) = (power.numerator, power.denominator);
        let dimensions = self
            .dimensions
            .iter()
            .map(|(name, exponent)| {
                let product = i32::from(*exponent) * numerator;
                if product % denominator != 0 {
                    return Err("A fractional power must leave integer unit dimensions.".into());
                }
                Ok((name.clone(), dimension_power(product / denominator)?))
            })
            .collect::<Result<_>>()?;
        Self::checked(
            format!("{}^({numerator}/{denominator})", grouped(&self.label)),
            power.apply(self.scale)?,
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

/// Canonical spelling, preserving the owning catalog's exact symbol. This is
/// metadata only; no magnitude is relabelled or numerically converted here.
pub(crate) fn canonical_symbol(text: &str) -> Result<String> {
    let unit = Unit::parse(text)?;
    let text = text.trim();
    let normalized = normalized_unit(text);
    let symbol = CATALOG.with(|catalog| {
        let catalog = catalog.borrow();
        catalog.get(text).or_else(|| catalog.get(&normalized)).map(|record| record.0.clone())
    });
    Ok(symbol.unwrap_or_else(|| if unit.label.is_empty() { "1".into() } else { unit.label }))
}

/// Extract explicit column-header declarations. Unannotated titles are not
/// guesses; bracket/parenthesis declarations must name a recognized unit.
pub(crate) fn header_unit(header: &str) -> Result<String> {
    let text = header.trim();
    if !text.is_empty() {
        match canonical_symbol(text) {
            // A bare title like A, C, N or K is ambiguous. Only explicit
            // annotations and compound-unit headers declare a header unit;
            // the separate unit row accepts bare symbols without guessing.
            Ok(unit) if text.contains(['/', '*', '^', '·', '×']) => return Ok(unit),
            Ok(_) => return Ok(String::new()),
            Err(error) if error.starts_with("Unsupported logarithmic") => return Err(error),
            Err(_) => (),
        }
    }
    for (open, close) in [('[', ']'), ('(', ')')] {
        if text.ends_with(close) {
            let mut depth = 0;
            let index = text.char_indices().rev().find_map(|(index, ch)| {
                if ch == close { depth += 1; }
                if ch == open { depth -= 1; if depth == 0 { return Some(index); } }
                None
            });
            if let Some(index) = index {
                let declaration = &text[index + open.len_utf8()..text.len() - close.len_utf8()];
                // Parenthetical prose (e.g. Force (mean)) is still a title.
                // Square brackets explicitly declare units and fail closed.
                return match canonical_symbol(declaration) {
                    Ok(unit) => Ok(unit),
                    Err(error) if open == '[' => Err(format!("Header '{header}': {error}")),
                    Err(_) => Ok(String::new()),
                };
            }
        }
    }
    for (index, _) in text.match_indices('/') {
        if let Ok(unit) = canonical_symbol(&text[index + 1..]) { return Ok(unit); }
    }
    Ok(String::new())
}

/// Preserve raw column identity while avoiding a duplicated declaration in the
/// Data Setup display name ("Load [kN] (kN)"). Only strip a checked suffix.
pub(crate) fn header_title(header: &str) -> Result<String> {
    let text = header.trim();
    if header_unit(header)?.is_empty() || canonical_symbol(text).is_ok() {
        return Ok(header.to_owned());
    }
    for (open, close) in [('[', ']'), ('(', ')')] {
        if text.ends_with(close) {
            let mut depth = 0;
            for (index, ch) in text.char_indices().rev() {
                if ch == close { depth += 1; }
                if ch == open {
                    depth -= 1;
                    if depth == 0 { return Ok(text[..index].trim().to_owned()); }
                }
            }
        }
    }
    for (index, _) in text.match_indices('/') {
        if canonical_symbol(&text[index + 1..]).is_ok() {
            return Ok(text[..index].trim().to_owned());
        }
    }
    Ok(header.to_owned())
}

pub(crate) fn combine_symbols(op: &str, a: &str, b: &str) -> Result<String> {
    let result = (|| {
        let left = Unit::parse(a)?;
        let right = Unit::parse(b)?;
        let unit = match op {
            "+" | "-" => left.additive(&right, op == "-")?,
            "*" | "/" => left.combine(&right, op == "/")?,
            _ => return Err(format!("Unsupported unit operation: {op}")),
        };
        Ok(unit.name().to_owned())
    })();
    result.map_err(|error: String| format!("Unit operation '{op}' between '{a}' and '{b}': {error}"))
}

/// Shared scalar policy: missing array observations are handled by the caller,
/// but a scalar conversion cannot publish an invalid or overflowing result.
pub(crate) fn checked_affine(value: f64, factor: f64, offset: f64) -> Result<f64> {
    if !value.is_finite() || !factor.is_finite() || factor <= 0.0 || !offset.is_finite() {
        return Err("The value or unit conversion parameters are invalid.".into());
    }
    let result = value.mul_add(factor, offset);
    if !result.is_finite() {
        return Err("The converted value is outside the supported range.".into());
    }
    Ok(result)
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

/// Kelvin shift of a unit-scale temperature unit label (K = value + shift).
/// Non-unit-scale temperature units (for example degrees Fahrenheit) are
/// rejected here; callers that support them use `temperature_unit_kelvin_affine`.
#[allow(dead_code)]
pub(crate) fn temperature_unit_kelvin_shift(label: &str) -> Result<f64> {
    let (slope, offset) = temperature_unit_kelvin_affine(label)?;
    if (slope - 1.0).abs() > 1e-12 {
        return Err(format!(
            "'{}' is not a unit-scale temperature unit; use K or °C.",
            label.trim()
        ));
    }
    Ok(offset)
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

/// Fused domain ratios and unit scaling share this interpreter's checked math.
/// Missing observations stay excluded; newly overflowing conversions are errors.
pub(crate) fn stress_strain_values(
    force: &[f64], distance: &[f64], factors: (f64, f64, f64, f64),
    geometry: (f64, f64), raw_axes: (bool, bool),
) -> Result<(Vec<f64>, Vec<f64>)> {
    let x_scale = if raw_axes.0 { 1.0 } else {
        let percent = conversion("1", "%")?.0;
        factors.1 / geometry.1 * percent * factors.2
    };
    let y_scale = if raw_axes.1 { 1.0 } else { factors.0 / geometry.0 * factors.3 };
    // Validate composed coefficients even when every source observation is missing.
    checked_affine(0.0, x_scale, 0.0)?;
    checked_affine(0.0, y_scale, 0.0)?;
    let mut x = Vec::new();
    let mut y = Vec::new();
    for (&force, &distance) in force.iter().zip(distance) {
        if !force.is_finite() || !distance.is_finite() { continue; }
        x.push(checked_affine(distance, x_scale, 0.0)?);
        y.push(checked_affine(force, y_scale, 0.0)?);
    }
    Ok((x, y))
}
