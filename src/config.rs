use std::{env, fs, path::PathBuf};

use gtk4::{gio, glib, prelude::*};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Debug, PartialEq)]
pub struct Config {
    pub folders: Vec<String>,
    pub exclude: Vec<String>,
    pub terminal: Option<String>,
    pub editor: String,
    pub theme: Theme,
    /// "en" or "pt"; the locale decides when unset.
    pub language: Option<String>,
    /// Where web searches go, with `{}` standing for the query.
    pub search_url: String,
    pub suggestions: bool,
    /// Focus, short break and long break, in minutes.
    pub pomodoro: [u64; 3],
}

pub fn directory() -> PathBuf {
    glib::user_config_dir().join("busca")
}

fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
        .collect()
}

fn user_folders() -> Vec<String> {
    use glib::UserDirectory as Dir;
    let home = glib::home_dir();
    let kinds = [
        Dir::Desktop,
        Dir::Documents,
        Dir::Downloads,
        Dir::Pictures,
        Dir::Videos,
        Dir::Music,
    ];
    let mut folders: Vec<String> = Vec::new();
    for path in kinds.into_iter().filter_map(glib::user_special_dir) {
        let relative = path
            .strip_prefix(&home)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        if path != home && !relative.is_empty() && !folders.contains(&relative) {
            folders.push(relative);
        }
    }
    folders
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut config = Config {
            folders: Vec::new(),
            exclude: Vec::new(),
            terminal: None,
            editor: env::var("EDITOR")
                .ok()
                .filter(|e| !e.is_empty())
                .unwrap_or_else(|| "nvim".into()),
            theme: Theme::Auto,
            language: None,
            search_url: "https://www.google.com/search?q={}".into(),
            suggestions: true,
            pomodoro: [25, 5, 15],
        };
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "folders" => config.folders = list(value),
                "exclude" => config.exclude = list(value),
                "terminal" if !value.is_empty() => config.terminal = Some(value.into()),
                "editor" if !value.is_empty() => config.editor = value.into(),
                "search_url" if value.contains("{}") => config.search_url = value.into(),
                "suggestions" => config.suggestions = value != "off",
                "pomodoro" => {
                    for (slot, minutes) in config.pomodoro.iter_mut().zip(list(value)) {
                        *slot = minutes.parse().ok().filter(|m| *m > 0).unwrap_or(*slot);
                    }
                }
                "language" if matches!(value, "en" | "pt") => config.language = Some(value.into()),
                "theme" => {
                    config.theme = match value {
                        "light" => Theme::Light,
                        "dark" => Theme::Dark,
                        _ => Theme::Auto,
                    }
                }
                _ => {}
            }
        }
        config
    }

    pub fn load() -> Config {
        let mut config =
            Config::parse(&fs::read_to_string(directory().join("config")).unwrap_or_default());
        if config.folders.is_empty() {
            config.folders = user_folders();
        }
        config
    }

    pub fn light(&self) -> bool {
        match self.theme {
            Theme::Light => true,
            Theme::Dark => false,
            Theme::Auto => system_settings()
                .is_some_and(|settings| settings.string("color-scheme") == "prefer-light"),
        }
    }
}

pub fn system_settings() -> Option<gio::Settings> {
    let schema = "org.gnome.desktop.interface";
    gio::SettingsSchemaSource::default()?.lookup(schema, true)?;
    Some(gio::Settings::new(schema))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lists_and_ignores_comments() {
        let config = Config::parse(
            "# x\nfolders = Downloads, code ,\nexclude=/tools\ntheme = light\neditor = hx\npomodoro = 50, x\nsuggestions = off\n",
        );
        assert_eq!(config.folders, ["Downloads", "code"]);
        assert_eq!(config.exclude, ["/tools"]);
        assert_eq!((config.theme, config.editor.as_str()), (Theme::Light, "hx"));
        assert_eq!((config.pomodoro, config.suggestions), ([50, 5, 15], false));
    }
}
