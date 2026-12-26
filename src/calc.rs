struct Parser<'a> {
    rest: &'a str,
    operations: usize,
    depth: usize,
}

impl Parser<'_> {
    fn eat(&mut self, token: &str) -> bool {
        self.rest = self.rest.trim_start();
        let Some(rest) = self.rest.strip_prefix(token) else {
            return false;
        };
        self.rest = rest;
        true
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.eat("+") {
                value += self.product()?;
            } else if self.eat("-") {
                value -= self.product()?;
            } else {
                return Some(value);
            }
            self.operations += 1;
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        loop {
            if self.eat("*") || self.eat("×") || self.eat("x") {
                value *= self.signed()?;
            } else if self.eat("/") || self.eat("÷") {
                value /= self.signed()?;
            } else if self.eat("mod") {
                value %= self.signed()?;
            } else {
                return Some(value);
            }
            self.operations += 1;
        }
    }

    fn signed(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let value = if self.eat("-") {
            -self.signed()?
        } else {
            self.power()?
        };
        self.depth -= 1;
        Some(value)
    }

    fn power(&mut self) -> Option<f64> {
        let mut value = self.atom()?;
        while self.eat("%") {
            value /= 100.0;
            self.operations += 1;
        }
        if self.eat("^") {
            self.operations += 1;
            return Some(value.powf(self.signed()?));
        }
        Some(value)
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat("sqrt") || self.eat("√") {
            self.operations += 1;
            return Some(self.atom()?.sqrt());
        }
        if self.eat("(") {
            let value = self.sum()?;
            return self.eat(")").then_some(value);
        }
        self.rest = self.rest.trim_start();
        let end = self
            .rest
            .find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
            .unwrap_or(self.rest.len());
        let (number, rest) = self.rest.split_at(end);
        self.rest = rest;
        number.replace(',', ".").parse().ok()
    }
}

/// The value of an arithmetic expression; `None` for anything that is not a calculation.
pub fn evaluate(text: &str) -> Option<f64> {
    let mut parser = Parser {
        rest: text,
        operations: 0,
        depth: 0,
    };
    let value = parser.sum()?;
    let complete = parser.rest.trim().is_empty() || parser.rest.trim() == "=";
    (complete && parser.operations > 0 && value.is_finite()).then_some(value)
}

pub fn format(value: f64, decimal_comma: bool) -> String {
    let mut text = if value.abs() >= 1e15 {
        format!("{value:e}")
    } else {
        format!("{value:.10}")
    };
    if text.contains('.') && !text.contains('e') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    if text == "-0" {
        text = "0".into();
    }
    if decimal_comma {
        text = text.replace('.', ",");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_precedence_and_percent() {
        assert_eq!(evaluate("2 + 3 * 4"), Some(14.0));
        assert_eq!(evaluate("-2^2"), Some(-4.0));
        assert_eq!(evaluate("200 * 15%"), Some(30.0));
        assert_eq!(evaluate("sqrt(16) + 1,5"), Some(5.5));
        assert_eq!(format(evaluate("0.1+0.2").unwrap(), true), "0,3");
    }

    #[test]
    fn ignores_text_and_plain_numbers() {
        for text in ["brave", "2026", "v2", "1/0", "2 +", "(1+2", ""] {
            assert_eq!(evaluate(text), None, "{text}");
        }
        assert_eq!(evaluate(&"(".repeat(10_000)), None);
    }
}
