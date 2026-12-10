//! 문장 속 수식(`$...$`)을 유니코드 글자로 바꿔 읽기 좋게 보여 준다.
//! (블록 수식은 KaTeX 로 그리고, 여기는 가벼운 근사치다.)

const MACROS: &[(&str, &str)] = &[
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("vartheta", "ϑ"),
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
    ("varphi", "φ"),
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
    ("infty", "∞"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("sum", "∑"),
    ("prod", "∏"),
    ("int", "∫"),
    ("cdot", "·"),
    ("times", "×"),
    ("div", "÷"),
    ("pm", "±"),
    ("mp", "∓"),
    ("ast", "∗"),
    ("circ", "∘"),
    ("le", "≤"),
    ("leq", "≤"),
    ("ge", "≥"),
    ("geq", "≥"),
    ("ne", "≠"),
    ("neq", "≠"),
    ("approx", "≈"),
    ("equiv", "≡"),
    ("sim", "∼"),
    ("propto", "∝"),
    ("ll", "≪"),
    ("gg", "≫"),
    ("in", "∈"),
    ("notin", "∉"),
    ("subset", "⊂"),
    ("subseteq", "⊆"),
    ("supset", "⊃"),
    ("cup", "∪"),
    ("cap", "∩"),
    ("emptyset", "∅"),
    ("forall", "∀"),
    ("exists", "∃"),
    ("neg", "¬"),
    ("land", "∧"),
    ("lor", "∨"),
    ("to", "→"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("leftrightarrow", "↔"),
    ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"),
    ("mapsto", "↦"),
    ("ldots", "…"),
    ("cdots", "⋯"),
    ("dots", "…"),
    ("degree", "°"),
    ("angle", "∠"),
    ("perp", "⊥"),
    ("quad", "  "),
    ("qquad", "    "),
    (",", " "),
    (";", " "),
    (":", " "),
    ("!", ""),
    (" ", " "),
    ("left", ""),
    ("right", ""),
    ("displaystyle", ""),
    ("mathrm", ""),
    ("mathbf", ""),
    ("text", ""),
    ("langle", "⟨"),
    ("rangle", "⟩"),
    ("{", "{"),
    ("}", "}"),
    ("%", "%"),
    ("&", "&"),
    ("$", "$"),
    ("_", "_"),
];

fn sup(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '+' => '⁺',
        '-' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'n' => 'ⁿ',
        'i' => 'ⁱ',
        'x' => 'ˣ',
        'y' => 'ʸ',
        'a' => 'ᵃ',
        'b' => 'ᵇ',
        'c' => 'ᶜ',
        'd' => 'ᵈ',
        'e' => 'ᵉ',
        'k' => 'ᵏ',
        'm' => 'ᵐ',
        'p' => 'ᵖ',
        't' => 'ᵗ',
        'T' => 'ᵀ',
        c if "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱˣʸᵃᵇᶜᵈᵉᵏᵐᵖᵗᵀ".contains(c) => c,
        _ => return None,
    })
}

fn sub(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        '+' => '₊',
        '-' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        'a' => 'ₐ',
        'e' => 'ₑ',
        'i' => 'ᵢ',
        'j' => 'ⱼ',
        'k' => 'ₖ',
        'n' => 'ₙ',
        'm' => 'ₘ',
        'o' => 'ₒ',
        'p' => 'ₚ',
        'r' => 'ᵣ',
        's' => 'ₛ',
        't' => 'ₜ',
        'x' => 'ₓ',
        c if "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑᵢⱼₖₙₘₒₚᵣₛₜₓ".contains(c) => c,
        _ => return None,
    })
}

struct Reader<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Reader<'_> {
    /// `{...}` 한 덩어리 또는 글자 하나.
    fn group(&mut self) -> String {
        match self.chars.peek() {
            Some('{') => {
                self.chars.next();
                let mut depth = 1;
                let mut raw = String::new();
                for c in self.chars.by_ref() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    raw.push(c);
                }
                raw
            }
            Some('\\') => {
                self.chars.next();
                let mut raw = String::from("\\");
                while let Some(&c) = self.chars.peek() {
                    if c.is_ascii_alphabetic() {
                        raw.push(c);
                        self.chars.next();
                    } else {
                        break;
                    }
                }
                raw
            }
            Some(_) => self.chars.next().map(String::from).unwrap_or_default(),
            None => String::new(),
        }
    }
}

fn script(body: &str, map: fn(char) -> Option<char>, marker: char) -> String {
    let converted: Option<String> = body.chars().map(map).collect();
    match converted {
        Some(s) => s,
        None if body.chars().count() <= 1 => format!("{marker}{body}"),
        None => format!("{marker}({body})"),
    }
}

/// TeX 를 유니코드 글자로 바꾼다.
pub fn to_unicode(tex: &str) -> String {
    let mut out = String::new();
    let mut r = Reader {
        chars: tex.chars().peekable(),
    };
    while let Some(c) = r.chars.next() {
        match c {
            '\\' => {
                let mut name = String::new();
                match r.chars.peek().copied() {
                    Some(n) if n.is_ascii_alphabetic() => {
                        while let Some(&n) = r.chars.peek() {
                            if n.is_ascii_alphabetic() {
                                name.push(n);
                                r.chars.next();
                            } else {
                                break;
                            }
                        }
                    }
                    Some(n) => {
                        name.push(n);
                        r.chars.next();
                    }
                    None => {}
                }
                match name.as_str() {
                    "frac" | "dfrac" | "tfrac" => {
                        let (a, b) = (r.group(), r.group());
                        let (a, b) = (to_unicode(&a), to_unicode(&b));
                        let wrap = |s: String| if s.chars().count() > 1 { format!("({s})") } else { s };
                        out.push_str(&format!("{}/{}", wrap(a), wrap(b)));
                    }
                    "sqrt" => {
                        let a = r.group();
                        let a = to_unicode(&a);
                        out.push_str(&if a.chars().count() > 1 {
                            format!("√({a})")
                        } else {
                            format!("√{a}")
                        });
                    }
                    "\\" => out.push(' '),
                    _ => match MACROS.iter().find(|(k, _)| *k == name) {
                        Some((_, v)) => out.push_str(v),
                        None => out.push_str(&name),
                    },
                }
            }
            '^' => {
                let g = to_unicode(&r.group());
                out.push_str(&script(&g, sup, '^'));
            }
            '_' => {
                let g = to_unicode(&r.group());
                out.push_str(&script(&g, sub, '_'));
            }
            '{' | '}' => {}
            '~' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_unicode;

    #[test]
    fn converts_common_math() {
        assert_eq!(to_unicode("E = mc^2"), "E = mc²");
        assert_eq!(to_unicode("x_i + \\alpha"), "xᵢ + α");
        assert_eq!(to_unicode("\\frac{a+b}{2}"), "(a+b)/2");
        assert_eq!(to_unicode("\\sqrt{\\pi}"), "√π");
        assert_eq!(to_unicode("e^{-x^2}"), "e⁻ˣ²");
        assert_eq!(to_unicode("a \\le b"), "a ≤ b");
    }
}
