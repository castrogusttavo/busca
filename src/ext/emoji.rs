use std::sync::LazyLock;

use crate::{catalog::fold, text};

pub struct Emoji {
    pub symbol: &'static str,
    pub group: usize,
    pub name: &'static str,
    haystack: String,
}

const GROUPS: [(&str, &str); 10] = [
    ("Smileys & Emotion", "Carinhas e emoções"),
    ("People & Body", "Pessoas e corpo"),
    ("Components", "Componentes"),
    ("Animals & Nature", "Animais e natureza"),
    ("Food & Drink", "Comidas e bebidas"),
    ("Travel & Places", "Viagens e lugares"),
    ("Activities", "Atividades"),
    ("Objects", "Objetos"),
    ("Symbols", "Símbolos"),
    ("Flags", "Bandeiras"),
];

static ALL: LazyLock<Vec<Emoji>> = LazyLock::new(|| {
    include_str!("../../assets/emoji.tsv")
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let symbol = fields.next()?;
            let group = fields.next()?.parse().ok()?;
            let (english, portuguese) = (fields.next()?, fields.next()?);
            let words = fields.next().unwrap_or_default();
            Some(Emoji {
                symbol,
                group,
                name: text::tr(english, portuguese),
                haystack: fold(&format!("{english} {portuguese} {words}")),
            })
        })
        .collect()
});

pub fn group(index: usize) -> &'static str {
    GROUPS
        .get(index)
        .map_or("", |(english, portuguese)| text::tr(english, portuguese))
}

pub fn find(symbol: &str) -> Option<&'static Emoji> {
    ALL.iter().find(|emoji| emoji.symbol == symbol)
}

/// Emojis whose words start with every word of the query, names first, at most `limit`.
pub fn search(query: &str, limit: usize) -> Vec<&'static Emoji> {
    let wanted = fold(query);
    let words: Vec<&str> = wanted.split_whitespace().collect();
    let mut found: Vec<&Emoji> = ALL
        .iter()
        .filter(|emoji| {
            words.iter().all(|word| {
                emoji
                    .haystack
                    .split_whitespace()
                    .any(|own| own.starts_with(word))
            })
        })
        .collect();
    if !words.is_empty() {
        found.sort_by_key(|emoji| !fold(emoji.name).starts_with(&wanted));
    }
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_either_language() {
        for query in ["lollipop", "pirulito"] {
            assert!(search(query, 9).iter().any(|e| e.symbol == "🍭"), "{query}");
        }
        assert_eq!(search("", 5).len(), 5);
        assert!(find("😀").is_some() && search("zzzzz", 9).is_empty());
    }
}
