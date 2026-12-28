//! Calculator for the launcher: arithmetic, functions, percentages and units.

/// Evaluates `input`. Returns `None` unless it is clearly a calculation.
pub fn evaluate(input: &str) -> Option<String> {
    let text = input.trim().trim_start_matches('=').trim();
    if text.is_empty()
        || text.len() > 200
        || !text.contains(|c: char| c.is_ascii_digit() || c == 'π')
    {
        return None;
    }
    if let Some(v) = convert(text) {
        return Some(v);
    }
    // A bare number is not a question, unless it was written after "=".
    let plain = text.replace(',', "");
    if plain.parse::<f64>().is_ok() && !input.trim().starts_with('=') {
        return None;
    }
    let mut p = Parser {
        s: plain.chars().collect(),
        i: 0,
        depth: 0,
    };
    let v = p.sum()?;
    p.space();
    (p.i == p.s.len() && v.is_finite()).then(|| format(v))
}

fn format(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-9) {
        return format!("{v:e}");
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

struct Parser {
    s: Vec<char>,
    i: usize,
    depth: u32,
}

impl Parser {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    fn eat(&mut self, options: &[char]) -> Option<char> {
        self.space();
        let c = *self.s.get(self.i)?;
        options.contains(&c).then(|| {
            self.i += 1;
            c
        })
    }

    fn word(&mut self) -> String {
        self.space();
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_alphabetic()) {
            self.i += 1;
        }
        self.s[start..self.i]
            .iter()
            .collect::<String>()
            .to_lowercase()
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?.0;
        while let Some(op) = self.eat(&['+', '-', '−']) {
            let (r, percent) = self.product()?;
            // "200 + 10%" means ten percent of 200.
            let r = if percent { v * r } else { r };
            v = if op == '+' { v + r } else { v - r };
        }
        Some(v)
    }

    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut percent) = self.unary()?;
        loop {
            if let Some(op) = self.eat(&['*', '×', '/', '÷']) {
                let r = self.unary()?.0;
                v = if matches!(op, '*' | '×') {
                    v * r
                } else {
                    v / r
                };
            } else {
                let at = self.i;
                match self.word().as_str() {
                    "of" | "x" => v *= self.unary()?.0,
                    "mod" => v %= self.unary()?.0,
                    _ => {
                        self.i = at;
                        return Some((v, percent));
                    }
                }
            }
            percent = false;
        }
    }

    fn unary(&mut self) -> Option<(f64, bool)> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let out = match self.eat(&['-', '−', '+']) {
            Some('+') => self.unary()?,
            Some(_) => {
                let (v, p) = self.unary()?;
                (-v, p)
            }
            None => {
                let mut v = self.atom()?;
                if self.eat(&['^']).is_some() {
                    v = v.powf(self.unary()?.0);
                }
                while self.eat(&['!']).is_some() {
                    if v < 0.0 || v.fract() != 0.0 || v > 170.0 {
                        return None;
                    }
                    v = (1..=v as u32).map(f64::from).product();
                }
                let percent = self.eat(&['%']).is_some();
                (if percent { v / 100.0 } else { v }, percent)
            }
        };
        self.depth -= 1;
        Some(out)
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat(&['(']).is_some() {
            let v = self.sum()?;
            self.eat(&[')'])?;
            return Some(v);
        }
        if self.eat(&['π']).is_some() {
            return Some(std::f64::consts::PI);
        }
        self.space();
        let start = self.i;
        while self
            .s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_digit() || *c == '.')
        {
            self.i += 1;
        }
        if self.i > start {
            return self.s[start..self.i]
                .iter()
                .collect::<String>()
                .parse()
                .ok();
        }
        let name = self.word();
        match name.as_str() {
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            _ => {}
        }
        self.eat(&['('])?;
        let v = self.sum()?;
        self.eat(&[')'])?;
        Some(match name.as_str() {
            "sqrt" => v.sqrt(),
            "cbrt" => v.cbrt(),
            "sin" => v.sin(),
            "cos" => v.cos(),
            "tan" => v.tan(),
            "asin" => v.asin(),
            "acos" => v.acos(),
            "atan" => v.atan(),
            "ln" => v.ln(),
            "log" => v.log10(),
            "exp" => v.exp(),
            "abs" => v.abs(),
            "round" => v.round(),
            "floor" => v.floor(),
            "ceil" => v.ceil(),
            _ => return None,
        })
    }
}

/// `(names, dimension, factor to the base unit)`
const UNITS: &[(&[&str], u8, f64)] = &[
    (&["mm"], 0, 0.001),
    (&["cm"], 0, 0.01),
    (&["m", "meter", "meters", "metre", "metres"], 0, 1.0),
    (&["km", "kilometers", "kilometres"], 0, 1000.0),
    (&["in", "inch", "inches"], 0, 0.0254),
    (&["ft", "foot", "feet"], 0, 0.3048),
    (&["yd", "yard", "yards"], 0, 0.9144),
    (&["mi", "mile", "miles"], 0, 1609.344),
    (&["g", "gram", "grams"], 1, 1.0),
    (&["kg", "kilograms"], 1, 1000.0),
    (&["oz", "ounce", "ounces"], 1, 28.349_523_125),
    (&["lb", "lbs", "pound", "pounds"], 1, 453.592_37),
    (&["ml"], 2, 0.001),
    (&["l", "liter", "liters", "litre", "litres"], 2, 1.0),
    (&["gal", "gallon", "gallons"], 2, 3.785_411_784),
    (&["cup", "cups"], 2, 0.236_588_236_5),
    (&["kb"], 3, 1e3),
    (&["mb"], 3, 1e6),
    (&["gb"], 3, 1e9),
    (&["tb"], 3, 1e12),
    (&["kib"], 3, 1024.0),
    (&["mib"], 3, 1_048_576.0),
    (&["gib"], 3, 1_073_741_824.0),
    (&["s", "sec", "seconds"], 4, 1.0),
    (&["min", "minutes"], 4, 60.0),
    (&["h", "hr", "hours"], 4, 3600.0),
    (&["day", "days"], 4, 86400.0),
];

fn convert(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let (left, to) = lower
        .split_once(" to ")
        .or_else(|| lower.split_once(" in "))?;
    let to = to.trim().trim_start_matches('°');
    let left = left.trim();
    let split = left.find(|c: char| c.is_alphabetic() || c == '°')?;
    let value: f64 = left[..split].trim().replace(',', "").parse().ok()?;
    let from = left[split..].trim().trim_start_matches('°');
    let temp = |u: &str| match u {
        "c" | "celsius" => Some('c'),
        "f" | "fahrenheit" => Some('f'),
        "k" | "kelvin" => Some('k'),
        _ => None,
    };
    if let (Some(a), Some(b)) = (temp(from), temp(to)) {
        let c = match a {
            'f' => (value - 32.0) / 1.8,
            'k' => value - 273.15,
            _ => value,
        };
        let v = match b {
            'f' => c * 1.8 + 32.0,
            'k' => c + 273.15,
            _ => c,
        };
        return Some(format!(
            "{} °{}",
            format((v * 1e6).round() / 1e6),
            b.to_ascii_uppercase()
        ));
    }
    let find = |u: &str| UNITS.iter().find(|(names, ..)| names.contains(&u));
    let (a, b) = (find(from)?, find(to)?);
    (a.1 == b.1).then(|| {
        let v = value * a.2 / b.2;
        let digits = 6 - v.abs().max(1e-6).log10().floor() as i32;
        let scale = 10f64.powi(digits.clamp(0, 10));
        format!("{} {to}", format((v * scale).round() / scale))
    })
}

#[cfg(test)]
mod tests {
    use super::evaluate;

    #[test]
    fn arithmetic_and_units() {
        for (input, want) in [
            ("2+2", "4"),
            ("2 + 3 * 4", "14"),
            ("(2+3)*4", "20"),
            ("-2^2", "-4"),
            ("2^3^2", "512"),
            ("20% of 50", "10"),
            ("200 + 10%", "220"),
            ("1,000 * 3", "3000"),
            ("0.1 + 0.2", "0.3"),
            ("sqrt(16) + 5!", "124"),
            ("10 mod 3", "1"),
            ("= 5", "5"),
            ("100 f to c", "37.777778 °C"),
            ("5 km to mi", "3.106856 mi"),
            ("2 gb in mb", "2000 mb"),
        ] {
            assert_eq!(evaluate(input).as_deref(), Some(want), "{input}");
        }
    }

    #[test]
    fn ignores_ordinary_searches() {
        for input in [
            "",
            "report",
            "2024",
            "report 2024",
            "a+b",
            "1/0",
            "(1",
            "5 km to kg",
            "2 +",
        ] {
            assert_eq!(evaluate(input), None, "{input}");
        }
        assert_eq!(evaluate(&"(".repeat(150)), None);
        assert_eq!(evaluate(&format!("{}1", "-".repeat(150))), None);
    }
}
