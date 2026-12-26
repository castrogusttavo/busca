use std::sync::LazyLock;

use crate::config::Config;

static PORTUGUESE: LazyLock<bool> = LazyLock::new(|| {
    if let Some(language) = Config::load().language {
        return language == "pt";
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .is_some_and(|locale| locale.starts_with("pt"))
});

pub fn portuguese() -> bool {
    *PORTUGUESE
}

pub fn tr(english: &'static str, portuguese_text: &'static str) -> &'static str {
    if portuguese() {
        portuguese_text
    } else {
        english
    }
}
