//! The screens of the extensions, and what their rows do.

use std::{process::Command, rc::Rc, time::Duration};

use gtk4::{gdk, gio, glib, pango, prelude::*};

use super::{Action, Launcher, boxed, button, clear, clips, label, launch_context};
use crate::{
    catalog::{Item, Kind, Section},
    clipboard::{self, HISTORY},
    ext::{self, Extension, case, emoji, json, lorem, net, password, pomodoro},
    icons, notify,
    search::Filter,
    text::tr,
};

pub const LIST_WIDTH: i32 = 320;

#[derive(Default)]
pub struct State {
    pub preview: Option<gtk4::Label>,
    suggestions: Vec<String>,
    options: password::Options,
    secret: String,
    editor: Option<gtk4::TextView>,
    draft: String,
    result: Option<String>,
}

fn copied() -> String {
    HISTORY.with_borrow(|history| {
        let first = history.entries().next();
        first.map(|entry| entry.text.clone()).unwrap_or_default()
    })
}

fn row(kind: Kind, key: impl Into<String>, name: &str, detail: &str, glyph: &'static str) -> Item {
    let mut item = Item::value(kind, key.into(), name.to_string(), detail.to_string());
    item.glyph = glyph;
    item
}

fn emoji_row(found: &emoji::Emoji) -> Item {
    row(Kind::Emoji, found.symbol, found.name, "", "emoji")
}

fn web_row(query: &str, detail: &str) -> Item {
    row(Kind::Web, query, query, detail, "search")
}

/// Types into whatever has focus once the launcher is gone.
fn type_text(text: String) {
    glib::timeout_add_local_once(Duration::from_millis(150), move || {
        match Command::new("wtype").arg("--").arg(&text).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(_) => notify(
                tr("Copied", "Copiado"),
                tr(
                    "Install wtype to insert directly",
                    "Instale wtype para inserir direto",
                ),
            ),
        }
    });
}

fn open_url(url: &str) -> bool {
    let opened = gio::AppInfo::launch_default_for_uri(url, Some(&launch_context()));
    if let Err(error) = &opened {
        eprintln!("busca: {error}");
    }
    opened.is_ok()
}

fn copy_and_tell(text: &str, title: &str, body: &str) {
    if clipboard::set(text, false) {
        notify(title, body);
    } else {
        notify(tr("Could not copy", "Não foi possível copiar"), "wl-copy");
    }
}

/// Commands that act at once; `amount` is the number of lorem ipsum paragraphs.
pub fn run_instant(extension: Extension, amount: usize) {
    match extension {
        Extension::Lorem => copy_and_tell(
            &lorem::text(amount),
            "Lorem ipsum",
            tr(
                "Copied to the clipboard",
                "Copiado para a área de transferência",
            ),
        ),
        Extension::Ip => {
            glib::spawn_future_local(async {
                let Ok((public, local)) =
                    gio::spawn_blocking(|| (net::public_ip(), net::local_ip())).await
                else {
                    return;
                };
                let local = local.unwrap_or_else(|| "—".into());
                match public {
                    Some(public) => copy_and_tell(
                        &public,
                        &format!("IP {public}"),
                        &format!("{} {local}", tr("Copied. Local:", "Copiado. Local:")),
                    ),
                    None => notify(
                        tr("Could not get the public IP", "Não consegui o IP público"),
                        &format!("Local: {local}"),
                    ),
                }
            });
        }
        _ => {}
    }
}

impl Launcher {
    pub fn enter(self: &Rc<Self>, extension: Extension) {
        self.close_menu();
        self.view.set(Some(extension));
        self.filter.set(Filter::All);
        {
            let mut state = self.state.borrow_mut();
            state.files.clear();
            state.current = 0;
            state.views = State::default();
        }
        self.input
            .set_placeholder_text(Some(extension.placeholder()));
        self.input.set_text("");
        self.show_back();
        self.query_changed();
        self.input.grab_focus();
        if extension == Extension::Json {
            let editor = self.state.borrow().views.editor.clone();
            if let Some(editor) = editor {
                editor.grab_focus();
            }
        }
    }

    pub(super) fn leave(self: &Rc<Self>) {
        self.view.set(None);
        {
            let mut state = self.state.borrow_mut();
            state.current = 0;
            state.views = State::default();
        }
        self.input.set_placeholder_text(Some(tr(
            "Search apps, files and folders",
            "Buscar apps, arquivos e pastas",
        )));
        self.input.set_text("");
        self.show_back();
        self.query_changed();
        self.input.grab_focus();
    }

    pub(super) fn show_back(&self) {
        let inside = self.view.get().is_some();
        self.back.set_visible(inside);
        self.lens.set_visible(!inside);
        if let Some(arrow) = self.back.child().and_downcast::<gtk4::Image>() {
            icons::show(&arrow, None, "back", 20);
        }
    }

    pub(super) fn view_changed(self: &Rc<Self>, view: Extension, generation: u64) {
        self.state.borrow_mut().current = 0;
        match view {
            Extension::Password => self.new_secret(),
            Extension::Web => self.fetch_suggestions(generation),
            Extension::Pomodoro => self.tick(generation),
            _ => {}
        }
        self.render();
    }

    fn new_secret(&self) {
        let options = self.state.borrow().views.options;
        let length = password::length(&self.query());
        let secret = password::generate(length, options).unwrap_or_else(|error| {
            eprintln!("busca: {error}");
            String::new()
        });
        self.state.borrow_mut().views.secret = secret;
    }

    fn fetch_suggestions(self: &Rc<Self>, generation: u64) {
        let query = self.query();
        if query.is_empty() || !self.config.suggestions {
            self.state.borrow_mut().views.suggestions.clear();
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(200), move || {
            let Some(this) = weak.upgrade() else { return };
            if this.generation.get() != generation {
                return;
            }
            glib::spawn_future_local(async move {
                let found = gio::spawn_blocking(move || net::suggestions(&query)).await;
                if this.generation.get() == generation {
                    this.state.borrow_mut().views.suggestions = found.unwrap_or_default();
                    this.render();
                }
            });
        });
    }

    /// Redraws the running timer each second while its screen is open.
    fn tick(self: &Rc<Self>, generation: u64) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(1, move || {
            let Some(this) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if this.generation.get() != generation {
                return glib::ControlFlow::Break;
            }
            if this.state.borrow().menu.is_none() {
                this.render();
            }
            glib::ControlFlow::Continue
        });
    }

    pub(super) fn view_sections(&self, view: Extension, query: &str) -> Vec<Section> {
        let mut sections = match view {
            Extension::Clipboard => {
                vec![(tr("Copied recently", "Copiados recentemente"), clips(query))]
            }
            Extension::Emoji => self.emoji_sections(query),
            Extension::Case => self.case_sections(query),
            Extension::Password => self.password_sections(),
            Extension::Web => self.web_sections(query),
            Extension::Pomodoro => self.pomodoro_sections(),
            Extension::Json | Extension::Ip | Extension::Lorem => Vec::new(),
        };
        sections.retain(|(_, items)| !items.is_empty());
        sections
    }

    fn most_used<T>(&self, prefix: &str, limit: usize, find: impl Fn(&str) -> Option<T>) -> Vec<T>
    where
        T: Clone,
    {
        let usage = self.usage.borrow();
        let mut used: Vec<(u32, &str)> = usage
            .keys()
            .filter_map(|key| Some((usage.count(key), key.strip_prefix(prefix)?)))
            .collect();
        used.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        used.into_iter()
            .filter_map(|(_, id)| find(id))
            .take(limit)
            .collect()
    }

    fn emoji_sections(&self, query: &str) -> Vec<Section> {
        if query.is_empty() {
            let recent = self.most_used("emoji:", 8, |symbol| emoji::find(symbol).map(emoji_row));
            let first = emoji::search("", 40).into_iter().map(emoji_row).collect();
            return vec![
                (tr("Frequently used", "Mais usados"), recent),
                (emoji::group(0), first),
            ];
        }
        let mut sections: Vec<Section> = Vec::new();
        for found in emoji::search(query, 60) {
            let title = emoji::group(found.group);
            match sections.iter_mut().find(|(own, _)| *own == title) {
                Some((_, items)) => items.push(emoji_row(found)),
                None => sections.push((title, vec![emoji_row(found)])),
            }
        }
        sections
    }

    fn case_sections(&self, query: &str) -> Vec<Section> {
        let source = if query.is_empty() {
            copied()
        } else {
            query.to_string()
        };
        if !source.chars().any(char::is_alphanumeric) {
            return Vec::new();
        }
        let case_row = |id: &str| -> Option<Item> {
            let (id, title) = case::CASES.into_iter().find(|(own, _)| *own == id)?;
            let value = case::convert(id, &source);
            let shown: String = value
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(60)
                .collect();
            let mut item = row(Kind::Case, value, title, &shown, "case");
            item.id = case::CASES.iter().position(|(own, _)| *own == id)? as u64;
            Some(item)
        };
        let pinned = self.most_used("pin:", 14, case_row);
        let recent = self.most_used("case:", 3, case_row);
        let all = case::CASES
            .iter()
            .filter_map(|(id, _)| case_row(id))
            .collect();
        vec![
            (tr("Pinned", "Fixadas"), pinned),
            (tr("Recent", "Recentes"), recent),
            (tr("All", "Todas"), all),
        ]
    }

    fn password_sections(&self) -> Vec<Section> {
        let state = self.state.borrow();
        let options = state.views.options;
        let secret = &state.views.secret;
        let toggle = |id: &str, title: &str, on: bool| {
            let glyph = if on { "checked" } else { "unchecked" };
            row(Kind::Toggle, id, title, "", glyph)
        };
        let detail = format!("{} {}", secret.len(), tr("characters", "caracteres"));
        vec![
            (
                tr("Password", "Senha"),
                vec![row(
                    Kind::Secret,
                    secret.clone(),
                    secret,
                    &detail,
                    "password",
                )],
            ),
            (
                tr("Include", "Incluir"),
                vec![
                    toggle(
                        "upper",
                        tr("Uppercase letters", "Letras maiúsculas"),
                        options.upper,
                    ),
                    toggle("numbers", tr("Numbers", "Números"), options.numbers),
                    toggle("symbols", tr("Symbols", "Símbolos"), options.symbols),
                ],
            ),
        ]
    }

    fn web_sections(&self, query: &str) -> Vec<Section> {
        if query.is_empty() {
            return Vec::new();
        }
        let state = self.state.borrow();
        let others = state.views.suggestions.iter().filter(|s| *s != query);
        let rows = std::iter::once(query)
            .chain(others.map(String::as_str))
            .map(|text| web_row(text, ""))
            .collect();
        vec![(tr("Results", "Resultados"), rows)]
    }

    fn pomodoro_sections(&self) -> Vec<Section> {
        let timer = pomodoro::load();
        let now = pomodoro::now();
        let current = timer.map(|timer| {
            let (title, glyph) = if timer.paused {
                (tr("Resume", "Continuar"), "play")
            } else {
                (tr("Pause", "Pausar"), "pause")
            };
            let left = format!(
                "{} · {}",
                timer.phase.title(),
                pomodoro::clock(timer.left(now))
            );
            vec![
                row(Kind::Timer, "toggle", title, &left, glyph),
                row(Kind::Timer, "reset", tr("Reset", "Zerar"), "", "stop"),
            ]
        });
        let start = pomodoro::Phase::ALL
            .into_iter()
            .map(|phase| {
                let seconds = self.config.pomodoro[phase as usize] * 60;
                row(
                    Kind::Timer,
                    phase.id(),
                    phase.title(),
                    &pomodoro::clock(seconds),
                    "pomodoro",
                )
            })
            .collect();
        vec![
            (tr("Now", "Agora"), current.unwrap_or_default()),
            (tr("Start", "Começar"), start),
        ]
    }

    pub(super) fn command_section(&self, query: &str) -> Section {
        let mut commands = ext::matching(query);
        if let Some(amount) = lorem::requested(query) {
            let mut item = Extension::Lorem.item();
            item.id = amount as u64;
            commands.retain(|c| c.key != item.key);
            commands.insert(0, item);
        }
        (tr("Commands", "Comandos"), commands)
    }

    pub(super) fn web_section(&self, query: &str) -> Section {
        let detail = tr("Search the web", "Pesquisar na web");
        ("Web", vec![web_row(query, detail)])
    }

    /// Runs what belongs to the extensions; false leaves the item to the launcher.
    pub(super) fn run_view(self: &Rc<Self>, item: &Item, action: Action) -> bool {
        match (item.kind, action) {
            (Kind::Command, _) => {
                let Some(extension) = Extension::from_id(&item.key) else {
                    return true;
                };
                if extension.is_instant() {
                    self.close();
                    run_instant(extension, (item.id as usize).max(1));
                } else {
                    self.enter(extension);
                }
            }
            (Kind::Emoji, _) => {
                self.usage
                    .borrow_mut()
                    .record(&format!("emoji:{}", item.key));
                self.copy(&item.key);
                self.close();
                if action == Action::Open {
                    type_text(item.key.clone());
                }
            }
            (Kind::Case, action) => {
                let Some((id, _)) = case::CASES.get(item.id as usize) else {
                    return true;
                };
                if action == Action::Pin {
                    self.usage.borrow_mut().toggle(&format!("pin:{id}"));
                    self.render();
                    return true;
                }
                self.usage.borrow_mut().record(&format!("case:{id}"));
                self.copy(&item.key);
                self.close();
                if action == Action::Insert {
                    type_text(item.key.clone());
                }
            }
            (Kind::Secret, Action::Regenerate) => {
                self.new_secret();
                self.render();
            }
            (Kind::Secret, _) => {
                // marked sensitive, so the history never keeps it
                if clipboard::set(&item.key, true) {
                    self.update_footer(Some((tr("Password copied", "Senha copiada"), false)));
                } else {
                    let failed = tr(
                        "Could not copy: is wl-clipboard installed?",
                        "Não copiou: o wl-clipboard está instalado?",
                    );
                    self.update_footer(Some((failed, true)));
                }
            }
            (Kind::Toggle, _) => {
                {
                    let mut state = self.state.borrow_mut();
                    let options = &mut state.views.options;
                    match item.key.as_str() {
                        "upper" => options.upper = !options.upper,
                        "numbers" => options.numbers = !options.numbers,
                        _ => options.symbols = !options.symbols,
                    }
                }
                self.new_secret();
                self.render();
            }
            (Kind::Timer, _) => {
                let now = pomodoro::now();
                match item.key.as_str() {
                    "toggle" => pomodoro::save(pomodoro::load().map(|t| t.toggled(now))),
                    "reset" => pomodoro::save(None),
                    id => {
                        if let Some(phase) = pomodoro::Phase::from_id(id) {
                            let seconds = self.config.pomodoro[phase as usize] * 60;
                            pomodoro::save(Some(pomodoro::Timer::start(phase, seconds, now)));
                            self.close();
                            return true;
                        }
                    }
                }
                self.render();
            }
            (Kind::Web, Action::UseAsText) => self.set_query(&item.key),
            (Kind::Web, Action::Copy) => {
                self.copy(&item.key);
                self.close();
            }
            (Kind::Web, action) => {
                let mut url = net::search_url(&self.config.search_url, &item.key);
                if action == Action::CopyUrl {
                    self.copy(&url);
                    self.close();
                    return true;
                }
                if action == Action::AiSearch {
                    url.push_str("&udm=50");
                }
                if open_url(&url) {
                    self.close();
                } else {
                    self.update_footer(Some((
                        tr("Could not open", "Não foi possível abrir"),
                        true,
                    )));
                }
            }
            (Kind::Clip, _) => return false,
            _ => return false,
        }
        true
    }

    /// Keys that behave differently inside a screen; `None` leaves them to the launcher.
    pub(super) fn view_key(
        self: &Rc<Self>,
        key: gdk::Key,
        modifiers: gdk::ModifierType,
    ) -> Option<glib::Propagation> {
        let view = self.view.get()?;
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
        let stop = Some(glib::Propagation::Stop);
        if view == Extension::Json {
            return Some(self.json_key(key, control, shift));
        }
        let kind = self.selected().map(|i| i.kind);
        match key {
            gdk::Key::Escape if self.input.text().is_empty() || view == Extension::Password => {
                self.leave()
            }
            gdk::Key::BackSpace if self.input.text().is_empty() => self.leave(),
            gdk::Key::Tab if kind == Some(Kind::Web) => self.run(Action::UseAsText),
            gdk::Key::u if control => self.run(Action::CopyUrl),
            gdk::Key::p if control => self.run(Action::Pin),
            gdk::Key::r if control => self.run(Action::Regenerate),
            _ if enter && control && kind == Some(Kind::Web) => self.run(Action::AiSearch),
            _ if enter && control && kind == Some(Kind::Case) => self.run(Action::Insert),
            _ => return None,
        }
        stop
    }

    pub(super) fn view_hint(&self) -> Option<&'static str> {
        let view = self.view.get()?;
        Some(match view {
            Extension::Json if self.state.borrow().views.result.is_some() => {
                tr("Enter copy · Esc back", "Enter copiar · Esc voltar")
            }
            Extension::Json => tr(
                "Ctrl+Enter copy formatted · Ctrl+Shift+Enter view · Ctrl+M minify",
                "Ctrl+Enter copiar formatado · Ctrl+Shift+Enter ver · Ctrl+M minificar",
            ),
            Extension::Emoji => tr("Enter insert · Esc back", "Enter inserir · Esc voltar"),
            Extension::Case => tr("Enter copy · Ctrl+K actions", "Enter copiar · Ctrl+K ações"),
            Extension::Password => tr("Enter copy · Ctrl+R another", "Enter copiar · Ctrl+R outra"),
            Extension::Web => tr("Enter open · Ctrl+K actions", "Enter abrir · Ctrl+K ações"),
            Extension::Clipboard => tr("Enter copy · Esc back", "Enter copiar · Esc voltar"),
            _ => tr("Esc back", "Esc voltar"),
        })
    }

    pub(super) fn render_view_empty(&self, view: Extension) {
        let message = match view {
            Extension::Case => tr("Type or copy some text", "Digite ou copie um texto"),
            Extension::Web => tr("Type what to search for", "Digite o que pesquisar"),
            Extension::Clipboard => tr(
                "Nothing copied since busca started",
                "Nada copiado desde que a busca abriu",
            ),
            _ => tr("Nothing found", "Nada encontrado"),
        };
        let message = label(message, "muted");
        message.set_xalign(0.5);
        message.set_margin_top(32);
        message.set_margin_bottom(32);
        self.content.append(&message);
    }

    /// Puts the list on the left and the whole selected value on the right.
    pub(super) fn split_for_preview(&self) -> gtk4::Label {
        let list = boxed(gtk4::Orientation::Vertical, 0, "");
        while let Some(child) = self.content.first_child() {
            self.content.remove(&child);
            list.append(&child);
        }
        list.set_size_request(LIST_WIDTH, -1);
        let preview = label("", "value");
        preview.set_wrap(true);
        preview.set_wrap_mode(pango::WrapMode::WordChar);
        preview.set_max_width_chars(32);
        preview.set_lines(20);
        preview.set_ellipsize(pango::EllipsizeMode::End);
        preview.set_valign(gtk4::Align::Start);
        preview.set_hexpand(true);
        preview.set_margin_top(12);
        let split = boxed(gtk4::Orientation::Horizontal, 12, "");
        split.append(&list);
        split.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
        split.append(&preview);
        self.content.append(&split);
        preview
    }

    pub(super) fn update_preview(&self) {
        let preview = self.state.borrow().views.preview.clone();
        if let (Some(preview), Some(item)) = (preview, self.selected()) {
            preview.set_text(&item.key);
        }
    }

    fn typed_json(&self) -> String {
        let state = self.state.borrow();
        match &state.views.editor {
            Some(editor) => {
                let buffer = editor.buffer();
                let (start, end) = buffer.bounds();
                buffer.text(&start, &end, false).to_string()
            }
            None => state.views.draft.clone(),
        }
    }

    pub(super) fn render_json(self: &Rc<Self>) {
        let mut draft = self.typed_json();
        if draft.is_empty() {
            draft = Some(copied())
                .filter(|t| json::looks_like(t))
                .unwrap_or_default();
        }
        let result = self.state.borrow().views.result.clone();
        clear(&self.content);
        {
            let mut state = self.state.borrow_mut();
            state.items.clear();
            state.cells.clear();
            state.rows.clear();
            state.views.draft = draft.clone();
            state.views.editor = None;
        }
        let area = gtk4::ScrolledWindow::new();
        area.add_css_class("code");
        area.set_margin_top(12);
        area.set_margin_bottom(12);
        area.set_size_request(-1, 420);
        if let Some(result) = result {
            let view = label("", "value");
            view.set_markup(&highlighted(&result));
            view.set_valign(gtk4::Align::Start);
            area.set_child(Some(&view));
        } else {
            let editor = gtk4::TextView::new();
            editor.set_wrap_mode(gtk4::WrapMode::WordChar);
            editor.set_monospace(true);
            editor.buffer().set_text(&draft);
            area.set_child(Some(&editor));
            self.state.borrow_mut().views.editor = Some(editor.clone());
            editor.grab_focus();
        }
        self.content.append(&area);
        let copy = button("primary");
        copy.set_label(tr("Copy formatted", "Copiar formatado"));
        copy.set_halign(gtk4::Align::End);
        copy.set_margin_bottom(12);
        let weak = Rc::downgrade(self);
        copy.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.copy_json(json::pretty);
            }
        });
        self.content.append(&copy);
        self.ghost.set_text("");
        self.update_footer(None);
    }

    fn copy_json(self: &Rc<Self>, format: fn(&str) -> Result<String, String>) {
        match format(&self.typed_json()) {
            Ok(text) => {
                self.copy(&text);
                self.close();
            }
            Err(error) => self.invalid_json(&error),
        }
    }

    fn invalid_json(&self, error: &str) {
        let message = format!("{}: {error}", tr("Invalid JSON", "JSON inválido"));
        self.update_footer(Some((&message, true)));
    }

    fn json_key(self: &Rc<Self>, key: gdk::Key, control: bool, shift: bool) -> glib::Propagation {
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
        let viewing = self.state.borrow().views.result.is_some();
        match key {
            gdk::Key::Escape if viewing => {
                self.state.borrow_mut().views.result = None;
                self.render();
            }
            gdk::Key::Escape => self.leave(),
            gdk::Key::m | gdk::Key::M if control => self.copy_json(json::compact),
            _ if enter && control && shift => match json::pretty(&self.typed_json()) {
                Ok(text) => {
                    let draft = self.typed_json();
                    let mut state = self.state.borrow_mut();
                    state.views.draft = draft;
                    state.views.editor = None;
                    state.views.result = Some(text);
                    drop(state);
                    self.render();
                }
                Err(error) => self.invalid_json(&error),
            },
            _ if enter && (control || viewing) => self.copy_json(json::pretty),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }
}

/// Formatted JSON as Pango markup, cut off where a label would get too slow.
fn highlighted(text: &str) -> String {
    let (string, number) = if icons::light() {
        ("#a3261b", "#8a4b00")
    } else {
        ("#ff8f85", "#f2b272")
    };
    let cut: String = text.lines().take(600).collect::<Vec<_>>().join("\n");
    let mut markup = String::from("<tt>");
    for (token, run) in json::tokens(&cut) {
        let escaped = glib::markup_escape_text(run);
        let color = match token {
            json::Token::Text => Some(string),
            json::Token::Number | json::Token::Word => Some(number),
            json::Token::Key | json::Token::Other => None,
        };
        match color {
            Some(color) => {
                markup.push_str(&format!("<span foreground=\"{color}\">{escaped}</span>"));
            }
            None => markup.push_str(&escaped),
        }
    }
    markup.push_str("</tt>");
    markup
}
