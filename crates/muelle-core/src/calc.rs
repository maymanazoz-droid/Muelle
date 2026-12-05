//! The inline calculator of Spotlight: `2+2`, `(3.5 * 4) / 7`, `2^10`,
//! `sqrt(2)`, `15% of 80` is out of scope; percentages read as `/100`.

/// The value of `text` if it is an arithmetic expression, `None` otherwise
/// (plain words or numbers alone are not calculations).
#[must_use]
pub fn evaluate(text: &str) -> Option<f64> {
    let text = text.trim().trim_start_matches('=');
    // A lone number is not a calculation worth showing.
    if text.parse::<f64>().is_ok() || !text.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut parser = Parser {
        chars: text.chars().filter(|c| !c.is_whitespace()).collect(),
        at: 0,
    };
    let value = parser.sum()?;
    (parser.at == parser.chars.len() && value.is_finite()).then_some(value)
}

/// The result as Spotlight shows it: no trailing zeros, at most 10
/// significant digits, thousands not grouped.
#[must_use]
pub fn format(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        return format!("{value:.0}");
    }
    let digits = 10_i32 - value.abs().log10().ceil() as i32;
    let decimals = digits.clamp(0, 12) as usize;
    let text = format!("{value:.decimals$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.eat('+') {
                value += self.product()?;
            } else if self.eat('-') || self.eat('−') {
                value -= self.product()?;
            } else {
                return Some(value);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.power()?;
        loop {
            if self.eat('*') || self.eat('×') || self.eat('x') {
                value *= self.power()?;
            } else if self.eat('/') || self.eat('÷') {
                let divisor = self.power()?;
                if divisor == 0.0 {
                    return None;
                }
                value /= divisor;
            } else if self.peek() == Some('(') {
                // Implicit multiplication: 2(3+4).
                value *= self.power()?;
            } else {
                return Some(value);
            }
        }
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.eat('^') {
            // Right associative: 2^3^2 = 2^9.
            let exponent = self.power()?;
            return Some(base.powf(exponent));
        }
        Some(base)
    }

    fn unary(&mut self) -> Option<f64> {
        if self.eat('-') || self.eat('−') {
            return self.unary().map(|value| -value);
        }
        if self.eat('+') {
            return self.unary();
        }
        let mut value = self.atom()?;
        while self.eat('%') {
            value /= 100.0;
        }
        Some(value)
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let value = self.sum()?;
            return self.eat(')').then_some(value);
        }
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == ',')
        {
            self.at += 1;
        }
        if self.at > start {
            let number: String = self.chars[start..self.at]
                .iter()
                .filter(|c| **c != ',')
                .collect();
            return number.parse().ok();
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.at += 1;
        }
        let name: String = self.chars[start..self.at]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        match name.as_str() {
            "pi" => Some(std::f64::consts::PI),
            "e" => Some(std::f64::consts::E),
            "" => None,
            function => {
                let argument = self.atom()?;
                Some(match function {
                    "sqrt" => argument.sqrt(),
                    "sin" => argument.sin(),
                    "cos" => argument.cos(),
                    "tan" => argument.tan(),
                    "ln" => argument.ln(),
                    "log" => argument.log10(),
                    "abs" => argument.abs(),
                    _ => return None,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(text: &str) -> Option<String> {
        evaluate(text).map(format)
    }

    #[test]
    fn arithmetic_with_precedence() {
        assert_eq!(calc("2+3*4").as_deref(), Some("14"));
        assert_eq!(calc("(2+3)*4").as_deref(), Some("20"));
        assert_eq!(calc("10 / 4").as_deref(), Some("2.5"));
        assert_eq!(calc("2^3^2").as_deref(), Some("512"));
        assert_eq!(calc("-3 + 5").as_deref(), Some("2"));
        assert_eq!(calc("2(3+4)").as_deref(), Some("14"));
        assert_eq!(calc("50%*80").as_deref(), Some("40"));
        assert_eq!(calc("1,000 + 1").as_deref(), Some("1001"));
        assert_eq!(calc("3 x 4").as_deref(), Some("12"));
    }

    #[test]
    fn functions_and_constants() {
        assert_eq!(calc("sqrt(16)").as_deref(), Some("4"));
        assert_eq!(calc("2*pi").as_deref(), Some("6.283185307"));
        assert_eq!(calc("1/3").as_deref(), Some("0.3333333333"));
    }

    #[test]
    fn not_calculations() {
        assert_eq!(calc("notepad"), None);
        assert_eq!(calc("42"), None);
        assert_eq!(calc("2+"), None);
        assert_eq!(calc("1/0"), None);
        assert_eq!(calc("(2+3"), None);
        assert_eq!(calc("foo(2)"), None);
    }
}
