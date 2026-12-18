//! Vertical linear gradient sampling on a premultiplied stop table.
const SIZE: usize = 1024;
type Color = [u16; 4];

fn table(stops: &[(f64, Color)]) -> Option<[Color; SIZE]> {
    let &(first_pos, first) = stops.first()?;
    let &(last_pos, last) = stops.last()?;
    if !(0. ..=1.).contains(&first_pos)
        || !(0. ..=1.).contains(&last_pos)
        || !stops.windows(2).all(|w| w[0].0 < w[1].0)
    {
        return None;
    }
    let mut colors = [first; SIZE];
    if stops.len() == 1 {
        return Some(colors);
    }
    if stops.len() == 2 {
        let a = (first_pos * (SIZE - 1) as f64).round() as usize;
        let b = (last_pos * (SIZE - 1) as f64).round() as usize;
        if b > a {
            let step = std::array::from_fn::<_, 4, _>(|i| {
                ((f64::from(last[i]) - f64::from(first[i])) * 65536. / (b - a) as f64).round()
                    as i64
            });
            for (index, color) in colors.iter_mut().enumerate().take(b).skip(a + 1) {
                *color = std::array::from_fn(|i| {
                    ((i64::from(first[i]) * 65536 + 32768 + step[i] * (index - a) as i64) >> 16)
                        as u16
                });
            }
        }
        colors[b.max(a.saturating_add(1)).min(SIZE)..].fill(last);
        return Some(colors);
    }
    let mut segment = 0;
    let mut t = 0.;
    let mut step = 0.;
    let mut prior_segment = None;
    for (index, color) in colors.iter_mut().enumerate().skip(1) {
        let p = (index as f64 + 0.5) / SIZE as f64;
        if p <= first_pos {
            continue;
        }
        if p >= last_pos || index == SIZE - 1 {
            *color = last;
            continue;
        }
        while p > stops[segment + 1].0 {
            segment += 1;
        }
        let (a, from) = stops[segment];
        let (b, to) = stops[segment + 1];
        if prior_segment == Some(segment) {
            t += step;
        } else {
            let rate = 256. / (b - a);
            t = (p - a) * rate;
            step = rate / SIZE as f64;
            prior_segment = Some(segment);
        }
        let weight = t.round().clamp(0., 256.) as u32;
        *color = std::array::from_fn(|i| {
            (((u32::from(from[i]) * (256 - weight)) >> 8) + ((u32::from(to[i]) * weight) >> 8))
                as u16
        });
    }
    Some(colors)
}

pub fn vertical_rows(
    height: i32,
    scale: f64,
    [from, to]: [f64; 2],
    stops: &[(f64, Color)],
) -> Option<Vec<[u8; 4]>> {
    let span = to - from;
    if !(scale.is_finite() && scale > 0. && from.is_finite() && to.is_finite() && span != 0.) {
        return None;
    }
    let dy = span / (span * span);
    let step = dy / scale * (SIZE - 1) as f64 * 256.;
    let offset = (dy * (0.5 / scale) - dy * from) * (SIZE - 1) as f64 * 256.;
    if [step, offset, step * f64::from(height - 1) + offset]
        .iter()
        .any(|x| !x.is_finite() || x.abs() >= f64::from(i32::MAX - 256))
    {
        return None;
    }
    let table = table(stops)?;
    let byte = |v: u16| ((u32::from(v) + 128) / 257) as u8;
    Some(
        (0..height)
            .map(|y| {
                let pos = (step as i64 * i64::from(y) + offset as i64 + 128) >> 8;
                let [r, g, b, a] = table[pos.clamp(0, (SIZE - 1) as i64) as usize].map(byte);
                [b, g, r, a]
            })
            .collect(),
    )
}
