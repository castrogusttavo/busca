const PARAGRAPHS: [&str; 5] = [
    "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.",
    "Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.",
    "Curabitur pretium tincidunt lacus. Nulla gravida orci a odio. Nullam varius, turpis et commodo pharetra, est eros bibendum elit, nec luctus magna felis sollicitudin mauris. Integer in mauris eu nibh euismod gravida.",
    "Praesent dapibus, neque id cursus faucibus, tortor neque egestas augue, eu vulputate magna eros eu erat. Aliquam erat volutpat. Nam dui mi, tincidunt quis, accumsan porttitor, facilisis luctus, metus.",
    "Pellentesque habitant morbi tristique senectus et netus et malesuada fames ac turpis egestas. Vestibulum tortor quam, feugiat vitae, ultricies eget, tempor sit amet, ante. Donec eu libero sit amet quam egestas semper.",
];

/// How many paragraphs "lorem" or "lorem 3" asks for.
pub fn requested(query: &str) -> Option<usize> {
    let mut words = query.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("lorem") {
        return None;
    }
    match words.next() {
        None => Some(1),
        Some("ipsum") => Some(words.next().and_then(|n| n.parse().ok()).unwrap_or(1)),
        Some(number) => number.parse().ok(),
    }
    .map(|n: usize| n.clamp(1, 20))
}

pub fn text(paragraphs: usize) -> String {
    let chosen: Vec<&str> = PARAGRAPHS
        .iter()
        .copied()
        .cycle()
        .take(paragraphs)
        .collect();
    chosen.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_requested_amount() {
        assert_eq!(requested("lorem"), Some(1));
        assert_eq!(requested("Lorem ipsum 3"), Some(3));
        assert_eq!(requested("lorem 99"), Some(20));
        assert_eq!(requested("lore"), None);
        assert_eq!(text(7).split("\n\n").count(), 7);
    }
}
