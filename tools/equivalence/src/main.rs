#![forbid(unsafe_code)]
pub use carbonplot_core::Error;
mod original_numeric;
mod original_distribution {
    include!("original_distribution.rs");

    pub fn probe(values: &[f64], violin: bool, count: usize) -> Result<Vec<u64>, &'static str> {
        let mut result = statistics(values.to_vec());
        if !result.values.is_empty() {
            if violin { violin_geometry(&mut result)?; }
            else { box_geometry(&mut result, count); }
        }
        let mut bits = Vec::new();
        for field in [&result.values[..], &result.summary, &result.outliers, &result.coordinates, &result.density] {
            bits.push(field.len() as u64);
            bits.extend(field.iter().map(|v| v.to_bits()));
        }
        for field in [&result.outline, &result.segments] {
            bits.push(field.len() as u64);
            for (x,y) in field { bits.extend([x.to_bits(), y.to_bits()]); }
        }
        Ok(bits)
    }

}
mod production_distribution {
    include!("../../../crates/carbonplot-core/src/distribution.rs");

    pub fn probe(values: &[f64], violin: bool, count: usize) -> Result<Vec<u64>, &'static str> {
        let mut result = statistics(values.to_vec());
        if !result.values.is_empty() {
            if violin { violin_geometry(&mut result)?; }
            else { box_geometry(&mut result, count); }
        }
        let mut bits = Vec::new();
        for field in [&result.values[..], &result.summary, &result.outliers, &result.coordinates, &result.density] {
            bits.push(field.len() as u64);
            bits.extend(field.iter().map(|v| v.to_bits()));
        }
        for field in [&result.outline, &result.segments] {
            bits.push(field.len() as u64);
            for (x,y) in field { bits.extend([x.to_bits(), y.to_bits()]); }
        }
        Ok(bits)
    }

}
use carbonplot_core::{numeric, distribution};

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}
fn bits(a: f64, b: f64) {
    assert_eq!(a.to_bits(), b.to_bits(), "float bits differ: {a:?} vs {b:?}");
}
fn compare(values: &[f64], count: usize, checked: &mut usize) {
    bits(original_numeric::compensated(values.iter().copied()), numeric::compensated(values.iter().copied()));
    bits(original_numeric::mean(values.iter().copied()), numeric::mean(values.iter().copied()));
    *checked += 2;
    let mut sorted: Vec<_> = values.iter().copied().filter(|v| v.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    if !sorted.is_empty() {
        for fraction in [0.0, 0.01, 0.25, 0.5, 0.75, 0.99, 1.0] {
            bits(original_distribution::percentile(&sorted, fraction), distribution::percentile(&sorted, fraction));
            *checked += 1;
        }
    }
    for violin in [false, true] {
        let original = original_distribution::probe(values, violin, count);
        let production = production_distribution::probe(values, violin, count);
        assert_eq!(original, production, "raw distribution differs, violin={violin}, input={values:?}");
        let old = original_distribution::geometry_json(values, violin, count);
        let new = distribution::geometry_json(values, violin, count).map_err(|e| e.to_string());
        assert_eq!(new, production_distribution::geometry_json(values, violin, count).map_err(|e| e.to_string()));
        assert_eq!(old, new);
        if let (Ok(old), Ok(new)) = (&old, &new) {
            assert_eq!(serde_json::to_vec(old).unwrap(), serde_json::to_vec(new).unwrap());
        }
        *checked += 2;
    }
}
fn main() {
    let mut state = 0x4341_5242_4f4e_0002u64;
    let mut checked = 0;
    let edge_cases = vec![vec![], vec![7.0], vec![-0.0], vec![0.0, -0.0],
        vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY],
        vec![1e16, 1.0, -1e16], vec![1e308, 1e308], vec![-1e308, 1e308],
        vec![f64::from_bits(1), f64::from_bits(2)], vec![0.0, f64::from_bits(1)],
        vec![100.0, 2.0, 1.0, 3.0, 4.0, 5.0, -100.0, f64::NAN]];
    for values in &edge_cases { compare(values, 3, &mut checked); }
    for case in 0..2048 {
        let length = (next(&mut state) % 65) as usize;
        let values: Vec<_> = (0..length).map(|_| {
            let raw = next(&mut state);
            match case % 4 {
                0 => (raw as i64 as f64) / 1e15,
                1 => 1e12 + (raw % 10000) as f64 / 16.0,
                2 => f64::from_bits(raw),
                _ => [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 7.0, -7.0, f64::from_bits(1)][(raw % 8) as usize],
            }
        }).collect();
        compare(&values, case % 12, &mut checked);
    }
    for _ in 0..16384 {
        let a = f64::from_bits(next(&mut state));
        let b = f64::from_bits(next(&mut state));
        let t = f64::from_bits(next(&mut state));
        for t in [t, 0.0, 1.0, 0.25, 0.75] {
            bits(original_numeric::lerp(a,b,t), numeric::lerp(a,b,t));
            checked += 1;
        }
    }
    println!("PASS: seed=0x434152424f4e0002; 2059 datasets; 81920 lerp cases; {checked} comparisons; zero mismatches (raw f64 bits including NaN/gaps, JSON bytes, errors)");
}
