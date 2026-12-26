/// Splits text into words at spaces, punctuation and lower-to-upper changes.
fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    let mut word = String::new();
    for (index, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        let previous = index.checked_sub(1).map(|i| chars[i]);
        let next_lower = chars.get(index + 1).is_some_and(|n| n.is_lowercase());
        let boundary = c.is_uppercase()
            && previous.is_some_and(|p| {
                p.is_lowercase() || p.is_numeric() || (p.is_uppercase() && next_lower)
            });
        if boundary && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
    })
}

const SMALL: [&str; 14] = [
    "a", "an", "and", "as", "at", "but", "by", "for", "in", "of", "on", "or", "the", "to",
];

fn sentence(text: &str) -> String {
    let mut start = true;
    text.to_lowercase()
        .chars()
        .flat_map(|c| {
            let upper = start && c.is_alphabetic();
            if c.is_alphanumeric() {
                start = false;
            } else if matches!(c, '.' | '!' | '?' | '\n') {
                start = true;
            }
            if upper {
                c.to_uppercase().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}

pub const CASES: [(&str, &str); 14] = [
    ("camel", "camelCase"),
    ("pascal", "PascalCase"),
    ("snake", "snake_case"),
    ("kebab", "kebab-case"),
    ("constant", "CONSTANT_CASE"),
    ("title", "Title Case"),
    ("sentence", "Sentence case"),
    ("capital", "Capital Case"),
    ("lower", "lower case"),
    ("upper", "UPPER CASE"),
    ("dot", "dot.case"),
    ("path", "path/case"),
    ("header", "Header-Case"),
    ("swap", "sWAP cASE"),
];

pub fn convert(id: &str, text: &str) -> String {
    let words = words(text);
    let lower = |separator: &str| {
        let lowered: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
        lowered.join(separator)
    };
    let capital = |separator: &str| {
        let capital: Vec<String> = words.iter().map(|w| capitalized(w)).collect();
        capital.join(separator)
    };
    match id {
        "camel" => {
            let pascal = capital("");
            let mut chars = pascal.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_lowercase().collect::<String>() + chars.as_str()
            })
        }
        "pascal" => capital(""),
        "snake" => lower("_"),
        "kebab" => lower("-"),
        "constant" => lower("_").to_uppercase(),
        "title" => {
            let last = words.len().saturating_sub(1);
            let titled: Vec<String> = words
                .iter()
                .enumerate()
                .map(|(index, word)| {
                    let small = word.to_lowercase();
                    if index > 0 && index < last && SMALL.contains(&small.as_str()) {
                        small
                    } else {
                        capitalized(word)
                    }
                })
                .collect();
            titled.join(" ")
        }
        "sentence" => sentence(text),
        "capital" => capital(" "),
        "lower" => text.to_lowercase(),
        "upper" => text.to_uppercase(),
        "dot" => lower("."),
        "path" => lower("/"),
        "header" => capital("-"),
        _ => text
            .chars()
            .flat_map(|c| {
                if c.is_uppercase() {
                    c.to_lowercase().collect::<Vec<_>>()
                } else {
                    c.to_uppercase().collect()
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_between_cases() {
        let text = "parseHTTPResponse of_the-day";
        assert_eq!(convert("snake", text), "parse_http_response_of_the_day");
        assert_eq!(convert("camel", "I love rust"), "iLoveRust");
        assert_eq!(
            convert("title", "the lord of the rings"),
            "The Lord of the Rings"
        );
        assert_eq!(convert("sentence", "OLÁ. TUDO BEM?"), "Olá. Tudo bem?");
        assert_eq!(convert("camel", "  "), "");
    }
}
