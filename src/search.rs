use std::{collections::HashSet, process::Command, sync::LazyLock};

use gtk4::glib;

use crate::{catalog::home, config::Config, text::tr};

#[derive(Clone, Copy, PartialEq)]
pub enum Filter {
    All,
    Apps,
    Folders,
    Documents,
    Images,
    Pdf,
    Clipboard,
}

impl Filter {
    pub const ALL: [Filter; 7] = [
        Filter::All,
        Filter::Apps,
        Filter::Folders,
        Filter::Documents,
        Filter::Images,
        Filter::Pdf,
        Filter::Clipboard,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => tr("All", "Tudo"),
            Filter::Apps => "Apps",
            Filter::Folders => tr("Folders", "Pastas"),
            Filter::Documents => tr("Documents", "Documentos"),
            Filter::Images => tr("Images", "Imagens"),
            Filter::Pdf => "PDF",
            Filter::Clipboard => tr("Clipboard", "Copiados"),
        }
    }

    fn fd_types(self) -> Vec<&'static str> {
        let extensions: &[&str] = match self {
            Filter::All | Filter::Apps | Filter::Clipboard => {
                return vec!["--type", "f", "--type", "d"];
            }
            Filter::Folders => return vec!["--type", "d"],
            Filter::Documents => &[
                "pdf", "doc", "docx", "odt", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt",
                "pptx",
            ],
            Filter::Images => &["png", "jpg", "jpeg", "webp", "gif", "svg"],
            Filter::Pdf => &["pdf"],
        };
        let mut args = vec!["--type", "f"];
        args.extend(extensions.iter().flat_map(|e| ["-e", e]));
        args
    }
}

const SKIPPED: [&str; 7] = [
    "node_modules",
    "dist",
    "build",
    "target",
    "vendor",
    "coverage",
    "__pycache__",
];

// Debian and Ubuntu install fd as fdfind
static DEBIAN_NAMED: LazyLock<bool> = LazyLock::new(|| {
    glib::find_program_in_path("fd").is_none() && glib::find_program_in_path("fdfind").is_some()
});

fn fd(
    query: &str,
    filter: Filter,
    limit: &str,
    exclude: &[String],
    extra: &[&str],
    root: &str,
) -> Option<Vec<String>> {
    let mut words = query.split_whitespace();
    let first = words.next()?;
    let mut command = Command::new(if *DEBIAN_NAMED { "fdfind" } else { "fd" });
    command
        .current_dir(home())
        .args([
            "--ignore-case",
            "--fixed-strings",
            "--no-ignore-vcs",
            "--color=never",
        ])
        .args(["--max-results", limit])
        .args(filter.fd_types())
        .args(SKIPPED.iter().flat_map(|name| ["-E", name]))
        .args(exclude.iter().flat_map(|name| ["-E", name]))
        .args(extra)
        // fd refuses a path separator in the pattern unless it matches whole paths
        .args(query.contains('/').then_some("--full-path"))
        .args(words.map(|word| format!("--and={word}")))
        .arg("--")
        .arg(first)
        .arg(root);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(
        text.lines()
            .map(|line| line.trim_start_matches("./").to_string())
            .collect(),
    )
}

pub fn files(query: &str, filter: Filter, config: &Config) -> Option<Vec<String>> {
    let exclude = &config.exclude;
    std::thread::scope(|scope| {
        let mut searches =
            vec![scope.spawn(move || fd(query, filter, "20", exclude, &["--max-depth", "1"], "."))];
        for folder in config.folders.iter().filter(|f| home().join(f).is_dir()) {
            searches.push(scope.spawn(move || fd(query, filter, "60", exclude, &[], folder)));
        }
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for search in searches {
            found.extend(
                search
                    .join()
                    .ok()??
                    .into_iter()
                    .filter(|path| seen.insert(path.clone())),
            );
        }
        Some(found)
    })
}
