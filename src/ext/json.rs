use serde_json::Value;

/// Indented, keeping key order and number spelling; the error names line and column.
pub fn pretty(text: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    serde_json::to_string_pretty(&value).map_err(|error| error.to_string())
}

pub fn compact(text: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    Ok(value.to_string())
}

/// Whether text is worth offering as input: an object or a list.
pub fn looks_like(text: &str) -> bool {
    matches!(text.trim_start().chars().next(), Some('{' | '['))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Token {
    Key,
    Text,
    Number,
    Word,
    Other,
}

/// Splits formatted JSON into colored runs.
pub fn tokens(json: &str) -> Vec<(Token, &str)> {
    let bytes = json.as_bytes();
    let mut runs = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let token = match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(bytes.len());
                if json[at..].trim_start().starts_with(':') {
                    Token::Key
                } else {
                    Token::Text
                }
            }
            b'-' | b'0'..=b'9' => {
                while at < bytes.len() && b"+-.eE0123456789".contains(&bytes[at]) {
                    at += 1;
                }
                Token::Number
            }
            b't' | b'f' | b'n' => {
                while at < bytes.len() && bytes[at].is_ascii_lowercase() {
                    at += 1;
                }
                Token::Word
            }
            _ => {
                while at < bytes.len() && !b"\"-0123456789tfn".contains(&bytes[at]) {
                    at += 1;
                }
                Token::Other
            }
        };
        runs.push((token, &json[start..at]));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_without_reordering_or_rounding() {
        let text = r#"{"z":1.50,"a":[true,null,"x\"y"],"big":12345678901234567890123}"#;
        assert_eq!(compact(&pretty(text).unwrap()).unwrap(), text);
        assert!(pretty("{\"a\":}").unwrap_err().contains("line 1"));
    }

    #[test]
    fn colors_every_character_once() {
        let json = pretty(r#"{"a":"é","b":[-1.5e3,false]}"#).unwrap();
        let runs = tokens(&json);
        assert_eq!(runs.iter().map(|(_, run)| *run).collect::<String>(), json);
        assert!(runs.contains(&(Token::Key, "\"a\"")) && runs.contains(&(Token::Text, "\"é\"")));
    }
}
