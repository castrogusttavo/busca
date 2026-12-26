//! Extensions: each one is a screen inside the panel, or an instant command.

pub mod case;
pub mod emoji;
pub mod json;
pub mod lorem;
pub mod net;
pub mod password;
pub mod pomodoro;

use crate::{
    catalog::{Item, Kind, fold},
    text::tr,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Extension {
    Clipboard,
    Emoji,
    Case,
    Password,
    Web,
    Json,
    Pomodoro,
    Ip,
    Lorem,
}

impl Extension {
    pub const ALL: [Extension; 9] = [
        Extension::Clipboard,
        Extension::Emoji,
        Extension::Case,
        Extension::Password,
        Extension::Web,
        Extension::Json,
        Extension::Pomodoro,
        Extension::Ip,
        Extension::Lorem,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Extension::Clipboard => "clipboard",
            Extension::Emoji => "emoji",
            Extension::Case => "case",
            Extension::Password => "password",
            Extension::Web => "web",
            Extension::Json => "json",
            Extension::Pomodoro => "pomodoro",
            Extension::Ip => "ip",
            Extension::Lorem => "lorem",
        }
    }

    pub fn from_id(id: &str) -> Option<Extension> {
        Extension::ALL.into_iter().find(|e| e.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            Extension::Clipboard => tr("Clipboard", "Copiados"),
            Extension::Emoji => "Emoji",
            Extension::Case => tr("Change case", "Mudar caixa"),
            Extension::Password => tr("Password", "Senha"),
            Extension::Web => tr("Web search", "Buscar na web"),
            Extension::Json => tr("Format JSON", "Formatar JSON"),
            Extension::Pomodoro => "Pomodoro",
            Extension::Ip => tr("My IP", "Meu IP"),
            Extension::Lorem => "Lorem ipsum",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Extension::Clipboard => tr("Search copied text", "Buscar no que foi copiado"),
            Extension::Emoji => tr("Search emoji", "Buscar emoji"),
            Extension::Case => tr(
                "Type text, or convert what you copied",
                "Digite, ou converta o que copiou",
            ),
            Extension::Password => tr("Length (20)", "Tamanho (20)"),
            Extension::Web => tr("Search the web", "Pesquisar na web"),
            Extension::Json => tr("Format JSON", "Formatar JSON"),
            _ => self.title(),
        }
    }

    /// Words that find the command besides its title, in both languages.
    fn keywords(self) -> &'static str {
        match self {
            Extension::Clipboard => "clipboard history copiados historico area de transferencia",
            Extension::Emoji => "emoji carinha smile",
            Extension::Case => "change case camel snake kebab caixa maiuscula minuscula",
            Extension::Password => "password generate senha gerar",
            Extension::Web => "web search google pesquisar navegador browser",
            Extension::Json => "json format formatar minify",
            Extension::Pomodoro => "pomodoro timer foco focus pausa break",
            Extension::Ip => "my ip meu address endereco rede network",
            Extension::Lorem => "lorem ipsum placeholder texto",
        }
    }

    /// Runs right away instead of opening a screen.
    pub fn is_instant(self) -> bool {
        matches!(self, Extension::Ip | Extension::Lorem)
    }

    pub fn item(self) -> Item {
        let mut item = Item::value(
            Kind::Command,
            self.id().to_string(),
            self.title().to_string(),
            tr("Command", "Comando").to_string(),
        );
        item.glyph = self.id();
        item
    }
}

/// Commands whose title or keywords have a word starting with every word typed.
pub fn matching(query: &str) -> Vec<Item> {
    let wanted = fold(query);
    let words: Vec<&str> = wanted.split_whitespace().collect();
    Extension::ALL
        .into_iter()
        .filter(|extension| {
            let own = fold(&format!("{} {}", extension.title(), extension.keywords()));
            !words.is_empty()
                && words
                    .iter()
                    .all(|w| own.split_whitespace().any(|o| o.starts_with(w)))
        })
        .map(Extension::item)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_commands_by_word_start() {
        let ids = |query| -> Vec<String> { matching(query).into_iter().map(|i| i.key).collect() };
        assert_eq!(ids("senha"), ["password"]);
        assert_eq!(ids("meu ip"), ["ip"]);
        assert!(ids("").is_empty() && ids("brave").is_empty());
        for extension in Extension::ALL {
            assert_eq!(Extension::from_id(extension.id()), Some(extension));
        }
    }
}
