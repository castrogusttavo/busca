use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use gio_unix::DesktopAppInfo;
use gtk4::{gio, glib, prelude::*};

use crate::text::tr;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    App,
    Folder,
    File,
    Calc,
    Color,
    Clip,
    Command,
    Web,
    Emoji,
    Case,
    Secret,
    Toggle,
    Timer,
}

impl Kind {
    /// Shown as a full-width row whose main action copies its key.
    pub fn is_value(self) -> bool {
        !matches!(self, Kind::App | Kind::Folder | Kind::File | Kind::Command)
    }
}

#[derive(Clone)]
pub struct Item {
    pub kind: Kind,
    pub key: String,
    pub name: String,
    pub description: String,
    pub art: Option<gio::Icon>,
    /// Identifies a clipboard entry; 0 for everything else.
    pub id: u64,
    pub glyph: &'static str,
    haystack: String,
    category: usize,
}

const CATEGORIES: [(&str, &str, &[&str]); 4] = [
    ("Development", "Desenvolvimento", &["Development"]),
    ("Internet", "Internet", &["Network"]),
    (
        "Media",
        "Mídia",
        &["AudioVideo", "Audio", "Video", "Graphics"],
    ),
    ("System", "Sistema", &["System", "Settings", "Utility"]),
];
const OTHER: usize = CATEGORIES.len();
const IMAGES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "svg"];

pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

impl Item {
    pub fn value(kind: Kind, key: String, name: String, description: String) -> Item {
        Item {
            kind,
            haystack: fold(&name),
            art: None,
            id: 0,
            glyph: match kind {
                Kind::Calc => "calc",
                Kind::Color => "color",
                _ => "copy",
            },
            category: OTHER,
            key,
            name,
            description,
        }
    }
}

pub fn matches(item: &Item, query: &str) -> bool {
    fold(query)
        .split_whitespace()
        .all(|word| item.haystack.contains(word))
}

pub fn home() -> PathBuf {
    glib::home_dir()
}

pub fn apps() -> Vec<Item> {
    let mut apps: Vec<Item> = gio::AppInfo::all()
        .into_iter()
        .filter(|app| app.should_show())
        .filter_map(|app| app.downcast::<DesktopAppInfo>().ok())
        .filter_map(|app| {
            let key = app.id()?.to_string();
            let name = app.name().to_string();
            let generic = app
                .generic_name()
                .map(|g| g.to_string())
                .unwrap_or_default();
            let keywords: Vec<String> = app.keywords().iter().map(|k| k.to_string()).collect();
            let categories = app.categories().map(|c| c.to_string()).unwrap_or_default();
            let category = CATEGORIES
                .iter()
                .position(|(_, _, names)| categories.split(';').any(|c| names.contains(&c)))
                .unwrap_or(OTHER);
            Some(Item {
                kind: Kind::App,
                haystack: fold(&format!("{name} {generic} {} {key}", keywords.join(" "))),
                description: if generic.is_empty() {
                    tr("Application", "Aplicativo").into()
                } else {
                    generic
                },
                art: app.icon(),
                id: 0,
                glyph: "open",
                category,
                key,
                name,
            })
        })
        .collect();
    apps.sort_by_key(|app| fold(&app.name));
    apps
}

pub fn file(relative: &str) -> Item {
    let folder = relative.ends_with('/');
    let relative = relative.trim_end_matches('/');
    let path = home().join(relative);
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let extension = match path.extension() {
        Some(extension) if !folder => extension.to_string_lossy().to_lowercase(),
        _ => String::new(),
    };
    Item {
        kind: if folder { Kind::Folder } else { Kind::File },
        description: match (folder, extension.is_empty()) {
            (true, _) => tr("Folder", "Pasta").into(),
            (false, true) => tr("File", "Arquivo").into(),
            (false, false) => format!("{} {}", tr("File", "Arquivo"), extension.to_uppercase()),
        },
        id: 0,
        art: IMAGES
            .contains(&extension.as_str())
            .then(|| gio::FileIcon::new(&gio::File::for_path(&path)).upcast()),
        glyph: if folder { "folder" } else { glyph(&extension) },
        haystack: fold(&name),
        category: OTHER,
        key: path.to_string_lossy().into_owned(),
        name,
    }
}

fn glyph(extension: &str) -> &'static str {
    match extension {
        "pdf" => "pdf",
        "doc" | "docx" | "odt" | "txt" | "md" | "xls" | "xlsx" | "ods" | "csv" | "ppt" | "pptx" => {
            "doc"
        }
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => "image",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "video",
        "mp3" | "flac" | "ogg" | "wav" | "m4a" => "music",
        "zip" | "gz" | "xz" | "zst" | "7z" | "rar" | "tar" => "zip",
        "js" | "mjs" | "ts" | "tsx" | "jsx" | "py" | "go" | "rs" | "lua" | "sh" | "java"
        | "php" | "json" | "yaml" | "yml" | "toml" | "html" | "css" | "sql" => "code",
        _ => "file",
    }
}

pub fn editable(path: &Path) -> bool {
    if path.is_dir() {
        return true;
    }
    let mut start = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(4096).read_to_end(&mut start));
    read.is_ok() && !start.contains(&0)
}

#[derive(Default)]
pub struct Usage(HashMap<String, u32>);

impl Usage {
    fn path() -> PathBuf {
        std::env::var_os("XDG_STATE_HOME")
            .map_or_else(|| home().join(".local/state"), PathBuf::from)
            .join("busca/usage")
    }

    pub fn load() -> Self {
        let text = fs::read_to_string(Self::path()).unwrap_or_default();
        let entries = text.lines().filter_map(|line| {
            let (count, key) = line.split_once('\t')?;
            Some((key.to_string(), count.parse().ok()?))
        });
        Self(entries.collect())
    }

    /// Adds or removes a mark, such as a pinned entry.
    pub fn toggle(&mut self, key: &str) {
        if self.0.remove(key).is_none() {
            self.0.insert(key.to_string(), 1);
        }
        self.save();
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    pub fn count(&self, key: &str) -> u32 {
        self.0.get(key).copied().unwrap_or(0)
    }

    pub fn record(&mut self, key: &str) {
        *self.0.entry(key.to_string()).or_default() += 1;
        self.save();
    }

    fn save(&self) {
        let text: String = self
            .0
            .iter()
            .map(|(key, count)| format!("{count}\t{key}\n"))
            .collect();
        let path = Self::path();
        let written = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&path, text));
        if let Err(error) = written {
            eprintln!("busca: could not save usage: {error}");
        }
    }
}

pub fn origins(items: &[Item]) -> Vec<Option<String>> {
    let ancestors = |item: &Item| -> Vec<String> {
        let parents = std::path::Path::new(&item.key).ancestors().skip(1);
        parents
            .filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
            .collect()
    };
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let others: Vec<Vec<String>> = items
                .iter()
                .enumerate()
                .filter(|(other, twin)| *other != index && twin.name == item.name)
                .map(|(_, twin)| ancestors(twin))
                .collect();
            if !matches!(item.kind, Kind::File | Kind::Folder) || others.is_empty() {
                return None;
            }
            let own = ancestors(item);
            let telling =
                (0..own.len()).find(|&level| others.iter().all(|o| o.get(level) != own.get(level)));
            let parent = own.first()?;
            match telling {
                Some(level) if level > 0 => Some(format!("{}/{parent}", own[level])),
                _ => Some(parent.clone()),
            }
        })
        .collect()
}

pub type Section = (&'static str, Vec<Item>);

pub fn browse(apps: &[Item], usage: &Usage) -> Vec<Section> {
    let mut used: Vec<Item> = apps
        .iter()
        .filter(|a| usage.count(&a.key) > 0)
        .cloned()
        .collect();
    used.sort_by_key(|a| std::cmp::Reverse(usage.count(&a.key)));
    used.truncate(5);
    let mut sections = vec![(tr("Suggestions", "Sugestões"), used)];
    let titles = CATEGORIES
        .iter()
        .map(|(en, pt, _)| tr(en, pt))
        .chain([tr("Other", "Outros")]);
    for (category, title) in titles.enumerate() {
        sections.push((
            title,
            apps.iter()
                .filter(|a| a.category == category)
                .cloned()
                .collect(),
        ));
    }
    sections.retain(|(_, items)| !items.is_empty());
    sections
}

pub fn ranked(apps: &[Item], usage: &Usage, query: &str) -> Vec<Item> {
    let folded = fold(query);
    let first = folded.split_whitespace().next().unwrap_or_default();
    let mut found: Vec<Item> = apps.iter().filter(|a| matches(a, query)).cloned().collect();
    found.sort_by_key(|a| {
        std::cmp::Reverse((fold(&a.name).starts_with(first), usage.count(&a.key)))
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_every_word_ignoring_accents() {
        let item = file("Downloads/Relatório de Março.pdf");
        assert!(matches(&item, "marco relatorio"));
        assert!(!matches(&item, "relatorio abril"));
    }

    #[test]
    fn names_the_parent_only_for_repeated_names() {
        let items = [
            file("work/projects/demo/"),
            file("site/app/projects/demo/"),
            file("a/demo-ai/"),
        ];
        let expected = [
            Some("work/projects".to_string()),
            Some("app/projects".to_string()),
            None,
        ];
        assert_eq!(origins(&items), expected);
    }

    #[test]
    fn offers_the_editor_for_folders_and_text_only() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(editable(root) && editable(&root.join("Cargo.toml")));
        assert!(!editable(&std::env::current_exe().unwrap()));
        assert!(!editable(&root.join("missing")));
    }

    #[test]
    fn classifies_folders_and_images() {
        let folder = file("work/projects/demo/");
        assert!(folder.kind == Kind::Folder && folder.name == "demo" && folder.art.is_none());
        assert!(file("Pictures/a.PNG").art.is_some());
    }
}
