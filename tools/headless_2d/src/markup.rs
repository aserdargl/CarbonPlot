//! Superscripts, subscripts and symbols between dollar signs, such as
//! `$10^{-3}$`, `$x_i^2$` or `$\alpha$`.

/// Text in one size at one height.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Span {
    pub text: String,
    /// Relative to the line's size.
    pub size: f32,
    /// Baseline shift up in line sizes.
    pub rise: f32,
}

impl Span {
    pub fn plain(text: &str) -> Self {
        Self {
            text: text.into(),
            size: 1.0,
            rise: 0.0,
        }
    }
}

const SYMBOLS: [(&str, &str); 62] = [
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("iota", "ι"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("rho", "ρ"),
    ("sigma", "σ"),
    ("tau", "τ"),
    ("upsilon", "υ"),
    ("phi", "φ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Theta", "Θ"),
    ("Lambda", "Λ"),
    ("Xi", "Ξ"),
    ("Pi", "Π"),
    ("Sigma", "Σ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
    ("times", "×"),
    ("cdot", "·"),
    ("div", "÷"),
    ("pm", "±"),
    ("mp", "∓"),
    ("leq", "≤"),
    ("geq", "≥"),
    ("neq", "≠"),
    ("approx", "≈"),
    ("propto", "∝"),
    ("infty", "∞"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("sum", "∑"),
    ("prod", "∏"),
    ("int", "∫"),
    ("sqrt", "√"),
    ("degree", "°"),
    ("circ", "°"),
    ("angstrom", "Å"),
    ("ell", "ℓ"),
    ("hbar", "ℏ"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("to", "→"),
    ("in", "∈"),
    ("perp", "⊥"),
    ("parallel", "∥"),
    ("prime", "′"),
];

/// `None` when `text` has no complete pair of dollar signs. `\$` stands for a
/// plain one.
pub(crate) fn parse(text: &str) -> Option<Vec<Span>> {
    if !text.contains('$') {
        return None;
    }
    // A private character keeps escaped signs out of the pairs.
    let text = text.replace("\\$", "\u{e000}");
    let restore = |text: &str| text.replace('\u{e000}', "$");
    let pieces: Vec<&str> = text.split('$').collect();
    if pieces.len() < 3 && !text.contains('\u{e000}') {
        return None;
    }
    let mut spans = Vec::new();
    for (index, piece) in pieces.iter().enumerate() {
        if index % 2 == 0 {
            push(&mut spans, &restore(piece), 1.0, 0.0);
        } else if index + 1 == pieces.len() {
            push(&mut spans, &format!("${}", restore(piece)), 1.0, 0.0);
        } else {
            math(&mut spans, &restore(piece), 1.0, 0.0);
        }
    }
    Some(spans)
}

fn push(spans: &mut Vec<Span>, text: &str, size: f32, rise: f32) {
    if text.is_empty() {
        return;
    }
    match spans.last_mut() {
        Some(last) if last.size == size && last.rise == rise => last.text.push_str(text),
        _ => spans.push(Span {
            text: text.into(),
            size,
            rise,
        }),
    }
}

/// The next group in braces, command or character, and what follows it.
fn token(text: &str) -> (&str, &str) {
    if let Some(inner) = text.strip_prefix('{') {
        let mut depth = 1;
        for (index, character) in inner.char_indices() {
            depth += match character {
                '{' => 1,
                '}' => -1,
                _ => 0,
            };
            if depth == 0 {
                return (&inner[..index], &inner[index + 1..]);
            }
        }
        return (inner, "");
    }
    let letters = |text: &str| text.chars().take_while(char::is_ascii_alphabetic).count();
    let length = match text.strip_prefix('\\') {
        Some(name) => 1 + letters(name).max(name.chars().next().map_or(0, char::len_utf8)),
        None => text.chars().next().map_or(0, char::len_utf8),
    };
    text.split_at(length)
}

fn math(spans: &mut Vec<Span>, mut text: &str, size: f32, rise: f32) {
    while let Some(first) = text.chars().next() {
        if matches!(first, '^' | '_') {
            let (group, rest) = token(&text[1..]);
            let shift = if first == '^' { 0.36 } else { -0.18 };
            math(spans, group, (size * 0.7).max(0.45), rise + shift * size);
            text = rest;
            continue;
        }
        let (group, rest) = token(text);
        if first == '{' {
            math(spans, group, size, rise);
        } else if let Some(name) = group.strip_prefix('\\') {
            let symbol = SYMBOLS.iter().find(|(known, _)| *known == name);
            let symbol = symbol.map_or(if name == "," { " " } else { name }, |(_, s)| *s);
            push(spans, symbol, size, rise);
        } else {
            push(spans, if first == '-' { "−" } else { group }, size, rise);
        }
        text = rest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Vec<(String, i32)> {
        let spans = parse(text).unwrap();
        let level = |rise: f32| (rise * 100.).round() as i32;
        spans.into_iter().map(|s| (s.text, level(s.rise))).collect()
    }

    #[test]
    fn scripts_symbols_and_plain_dollars() {
        assert_eq!(
            shown("E $10^{-3}\\mu m$"),
            [("E 10", 0), ("−3", 36), ("μ m", 0)].map(|(t, r)| (t.to_owned(), r))
        );
        assert_eq!(
            shown("$x_i^2$"),
            [("x", 0), ("i", -18), ("2", 36)].map(|(t, r)| (t.to_owned(), r))
        );
        assert_eq!(parse("cost $5"), None);
        assert_eq!(shown("\\$5 to \\$6"), [("$5 to $6".to_owned(), 0)]);
        // Broken input is still shown.
        assert_eq!(shown("$a^$")[0].0, "a");
        assert_eq!(shown("$\\unknown{x$")[0].0, "unknownx");
        assert_eq!(shown("$é_ü$").len(), 2);
    }
}
