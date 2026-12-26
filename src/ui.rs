mod views;

pub use views::run_instant;

use std::{
    cell::{Cell, RefCell},
    ffi::{OsStr, OsString},
    path::Path,
    process::Command,
    rc::Rc,
    time::Duration,
};

use gtk4::{gdk, gio, glib, pango, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::{
    calc,
    catalog::{self, Item, Kind, Section, Usage},
    clipboard::{self, HISTORY},
    color::Color,
    config::Config,
    ext::Extension,
    icons,
    search::{self, Filter},
    text::{self, tr},
};

const COLUMNS: usize = 5;
const WIDTH: i32 = 680;
const CELL: i32 = 112;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Open,
    Edit,
    Reveal,
    Copy,
    Info,
    Remove,
    Insert,
    CopyUrl,
    AiSearch,
    UseAsText,
    Pin,
    Regenerate,
}

impl Action {
    fn available(item: &Item) -> Vec<Action> {
        match item.kind {
            Kind::App | Kind::Calc | Kind::Color | Kind::Command | Kind::Toggle | Kind::Timer => {
                return vec![Action::Open];
            }
            Kind::Clip => return vec![Action::Open, Action::Remove],
            Kind::Emoji => return vec![Action::Open, Action::Copy],
            Kind::Case => return vec![Action::Open, Action::Insert, Action::Pin],
            Kind::Secret => return vec![Action::Open, Action::Regenerate],
            Kind::Web => {
                return vec![
                    Action::Open,
                    Action::CopyUrl,
                    Action::AiSearch,
                    Action::Copy,
                    Action::UseAsText,
                ];
            }
            Kind::File | Kind::Folder => {}
        }
        let edit = catalog::editable(Path::new(&item.key)).then_some(Action::Edit);
        [Action::Open]
            .into_iter()
            .chain(edit)
            .chain([Action::Reveal, Action::Copy, Action::Info])
            .collect()
    }

    /// Title, key and glyph, as shown for that kind of item.
    fn describe(self, kind: Kind) -> (&'static str, &'static str, &'static str) {
        match self {
            Action::Open => match kind {
                Kind::Emoji => (tr("Insert", "Inserir"), "Enter", "open"),
                Kind::Web => (tr("Open in browser", "Abrir no navegador"), "Enter", "open"),
                Kind::Case | Kind::Secret => (tr("Copy", "Copiar"), "Enter", "copy"),
                _ => (tr("Open", "Abrir"), "Enter", "open"),
            },
            Action::Edit => (tr("Open in editor", "Abrir no editor"), "Ctrl+E", "code"),
            Action::Reveal => (
                tr("Show in folder", "Mostrar na pasta"),
                "Ctrl+Enter",
                "folder-open",
            ),
            Action::Copy => match kind {
                Kind::File | Kind::Folder => (tr("Copy path", "Copiar caminho"), "Ctrl+C", "copy"),
                _ => (tr("Copy", "Copiar"), "Ctrl+C", "copy"),
            },
            Action::Info => (tr("Details", "Informações"), "Ctrl+I", "info"),
            Action::Remove => (
                tr("Remove from history", "Tirar do histórico"),
                "Ctrl+D",
                "trash",
            ),
            Action::Insert => (
                tr("Type into the app", "Digitar no app"),
                "Ctrl+Enter",
                "open",
            ),
            Action::CopyUrl => (tr("Copy address", "Copiar endereço"), "Ctrl+U", "copy"),
            Action::AiSearch => (
                tr("Search in AI mode", "Buscar no modo IA"),
                "Ctrl+Enter",
                "web",
            ),
            Action::UseAsText => (tr("Use as search text", "Usar como texto"), "Tab", "search"),
            Action::Pin => (tr("Pin or unpin", "Fixar ou soltar"), "Ctrl+P", "pin"),
            Action::Regenerate => (tr("Generate another", "Gerar outra"), "Ctrl+R", "refresh"),
        }
    }
}

#[derive(Default)]
struct State {
    files: Vec<Item>,
    items: Vec<Item>,
    cells: Vec<gtk4::Button>,
    rows: Vec<(usize, usize)>,
    current: usize,
    menu: Option<gtk4::Popover>,
    details: bool,
    views: views::State,
}

pub struct Launcher {
    window: gtk4::ApplicationWindow,
    view: Cell<Option<Extension>>,
    back: gtk4::Button,
    config: std::sync::Arc<Config>,
    lens: gtk4::Image,
    input: gtk4::Text,
    ghost: gtk4::Label,
    best: gtk4::Image,
    chips: gtk4::Box,
    content: gtk4::Box,
    scroll: gtk4::ScrolledWindow,
    status: gtk4::Label,
    hint: gtk4::Label,
    retry: gtk4::Button,
    apps: Vec<Item>,
    usage: RefCell<Usage>,
    state: RefCell<State>,
    filter: Cell<Filter>,
    generation: Cell<u64>,
    searching: Cell<bool>,
    failed: Cell<bool>,
}

fn label(text: &str, class: &str) -> gtk4::Label {
    let label = gtk4::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

fn button(class: &str) -> gtk4::Button {
    let button = gtk4::Button::new();
    button.add_css_class(class);
    button.set_focusable(false);
    button
}

fn boxed(orientation: gtk4::Orientation, spacing: i32, class: &str) -> gtk4::Box {
    let container = gtk4::Box::new(orientation, spacing);
    if !class.is_empty() {
        container.add_css_class(class);
    }
    container
}

fn clear(container: &gtk4::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

fn readable_size(bytes: u64) -> String {
    let mut size = bytes as f64;
    let mut unit = 0;
    let units = ["B", "KB", "MB", "GB"];
    while size >= 1024.0 && unit < units.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    let decimals = usize::from(unit > 0);
    let text = format!("{size:.decimals$} {}", units[unit]);
    if text::portuguese() {
        text.replace('.', ",")
    } else {
        text
    }
}

fn launch_context() -> gio::AppLaunchContext {
    let context = gio::AppLaunchContext::new();
    for (name, _) in crate::OWN_ENVIRONMENT {
        context.unsetenv(name);
    }
    context
}

const TERMINALS: [&str; 5] = ["ghostty", "kitty", "alacritty", "foot", "wezterm"];

fn terminal(config: &Config) -> String {
    let chosen = config
        .terminal
        .clone()
        .or_else(|| std::env::var("TERMINAL").ok().filter(|t| !t.is_empty()));
    chosen.unwrap_or_else(|| {
        let installed = TERMINALS
            .into_iter()
            .find(|name| glib::find_program_in_path(name).is_some());
        installed.unwrap_or("xterm").to_string()
    })
}

fn in_terminal<I, S>(config: &Config, directory: &Path, command: I) -> Result<(), glib::Error>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let program = terminal(config);
    let name = Path::new(&program)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default();
    let mut process = Command::new(&program);
    process.current_dir(directory);
    match name {
        "ghostty" => {
            let mut working_directory = OsString::from("--working-directory=");
            working_directory.push(directory);
            process.arg(working_directory).arg("-e");
        }
        "wezterm" => {
            process.args(["start", "--"]);
        }
        _ => {
            process.arg("-e");
        }
    }
    process.args(command);
    for (name, _) in crate::OWN_ENVIRONMENT {
        process.env_remove(name);
    }
    let mut child = process
        .spawn()
        .map_err(|error| glib::Error::new(gio::IOErrorEnum::Failed, &error.to_string()))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn edit(item: &Item, config: &Config) -> Result<(), glib::Error> {
    let path = Path::new(&item.key);
    let mut command: Vec<&OsStr> = config.editor.split_whitespace().map(OsStr::new).collect();
    if item.kind == Kind::Folder {
        return in_terminal(config, path, command);
    }
    command.push(path.as_os_str());
    in_terminal(config, path.parent().unwrap_or(path), command)
}

fn swatch_into(image: &gtk4::Image, color: Color, size: i32) {
    let texture = gdk::MemoryTexture::new(
        1,
        1,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from(&color.rgba_bytes()),
        4,
    );
    image.set_widget_name("");
    image.set_pixel_size(size);
    image.set_paintable(Some(&texture));
}

fn preview(color: Color) -> gtk4::Box {
    let card = boxed(gtk4::Orientation::Vertical, 8, "swatch");
    card.set_halign(gtk4::Align::Center);
    let fill = gtk4::DrawingArea::new();
    fill.set_content_width(176);
    fill.set_content_height(104);
    fill.set_draw_func(move |_, context, _, _| {
        context.set_source_rgba(color.r, color.g, color.b, color.a);
        // a failed paint leaves the card empty; there is nothing to recover
        let _ = context.paint();
    });
    let frame = boxed(gtk4::Orientation::Vertical, 0, "fill");
    frame.set_overflow(gtk4::Overflow::Hidden);
    frame.append(&fill);
    card.append(&frame);
    card.append(&label(&color.hex(), "value"));
    card
}

fn age(entry: std::time::Instant) -> String {
    match entry.elapsed().as_secs() {
        0..60 => tr("just now", "agora").to_string(),
        seconds @ 60..3600 => format!("{} min", seconds / 60),
        seconds => format!("{} h", seconds / 3600),
    }
}

fn clips(query: &str) -> Vec<Item> {
    let wanted = catalog::fold(query);
    HISTORY.with_borrow(|history| {
        history
            .entries()
            .filter(|entry| catalog::fold(&entry.text).contains(&wanted))
            .map(|entry| {
                let lines = entry.text.lines().count();
                let kind = if Color::parse(&entry.text).is_some() {
                    tr("Color", "Cor").to_string()
                } else if entry.text.starts_with("http://") || entry.text.starts_with("https://") {
                    "Link".to_string()
                } else if lines > 1 {
                    format!("{lines} {}", tr("lines", "linhas"))
                } else {
                    tr("Text", "Texto").to_string()
                };
                let detail = format!("{kind} · {}", age(entry.copied));
                let mut item =
                    Item::value(Kind::Clip, entry.text.clone(), entry.text.clone(), detail);
                item.id = entry.id;
                item
            })
            .collect()
    })
}

fn shown_path(item: &Item) -> String {
    let home = catalog::home().to_string_lossy().into_owned();
    item.key
        .strip_prefix(&home)
        .map_or_else(|| item.key.clone(), |rest| format!("~{rest}"))
}

impl Launcher {
    pub fn open(app: &gtk4::Application) -> Rc<Self> {
        let window = gtk4::ApplicationWindow::new(app);
        window.add_css_class("busca");
        window.init_layer_shell();
        window.set_namespace(Some("busca"));
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }

        let root = boxed(gtk4::Orientation::Vertical, 0, "");
        let column = boxed(gtk4::Orientation::Vertical, 8, "column");
        column.set_halign(gtk4::Align::Center);
        column.set_margin_top(170);
        column.set_size_request(WIDTH, -1);

        let bar = boxed(gtk4::Orientation::Horizontal, 12, "glass");
        bar.add_css_class("searchbar");
        bar.set_size_request(WIDTH, 60);
        let lens = gtk4::Image::new();
        lens.add_css_class("lens");
        let input = gtk4::Text::new();
        input.add_css_class("query");
        input.set_placeholder_text(Some(tr(
            "Search apps, files and folders",
            "Buscar apps, arquivos e pastas",
        )));
        input.set_hexpand(true);
        let ghost = label("", "ghost");
        ghost.set_ellipsize(pango::EllipsizeMode::End);
        ghost.set_can_target(false);
        let field = gtk4::Overlay::new();
        field.set_child(Some(&input));
        field.add_overlay(&ghost);
        let best = gtk4::Image::new();
        best.set_size_request(32, 32);
        let back = button("back");
        back.set_visible(false);
        back.set_valign(gtk4::Align::Center);
        back.set_child(Some(&gtk4::Image::new()));
        bar.append(&back);
        bar.append(&lens);
        bar.append(&field);
        bar.append(&best);

        let panel = boxed(gtk4::Orientation::Vertical, 0, "glass");
        panel.set_size_request(WIDTH, -1);
        panel.set_overflow(gtk4::Overflow::Hidden);
        let chips = boxed(gtk4::Orientation::Horizontal, 8, "");
        chips.set_margin_start(16);
        chips.set_margin_top(12);
        chips.set_margin_bottom(8);
        let content = boxed(gtk4::Orientation::Vertical, 0, "");
        content.set_margin_start(16);
        content.set_margin_end(16);
        let scroll = gtk4::ScrolledWindow::new();
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(710);
        scroll.set_child(Some(&content));
        let footer = boxed(gtk4::Orientation::Horizontal, 8, "footer");
        let status = label("", "status");
        status.set_hexpand(true);
        status.set_ellipsize(pango::EllipsizeMode::Middle);
        let retry = button("primary");
        retry.set_label(tr("Try again", "Tentar de novo"));
        let hint = label("", "hint");
        footer.append(&status);
        footer.append(&retry);
        footer.append(&hint);
        panel.append(&chips);
        panel.append(&scroll);
        panel.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        panel.append(&footer);

        column.append(&bar);
        column.append(&panel);
        root.append(&column);
        window.set_child(Some(&root));

        let launcher = Rc::new(Launcher {
            window,
            view: Cell::new(None),
            back,
            config: std::sync::Arc::new(Config::load()),
            lens,
            input,
            ghost,
            best,
            chips,
            content,
            scroll,
            status,
            hint,
            retry,
            apps: catalog::apps(),
            usage: RefCell::new(Usage::load()),
            state: RefCell::default(),
            filter: Cell::new(Filter::All),
            generation: Cell::new(0),
            searching: Cell::new(false),
            failed: Cell::new(false),
        });
        launcher.connect(&root, &column);
        launcher.window.present();
        icons::show(&launcher.lens, None, "search", 24);
        launcher.input.grab_focus();
        launcher.render();
        launcher
    }

    fn connect(self: &Rc<Self>, root: &gtk4::Box, column: &gtk4::Box) {
        let weak = Rc::downgrade(self);
        self.input.connect_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.query_changed();
            }
        });
        let weak = Rc::downgrade(self);
        self.retry.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.query_changed();
            }
        });

        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| match weak.upgrade() {
            Some(this) => this.key(key, modifiers),
            None => glib::Propagation::Proceed,
        });
        self.window.add_controller(keys);

        let weak = Rc::downgrade(self);
        self.back.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.leave();
            }
        });

        let outside = gtk4::GestureClick::new();
        let weak = Rc::downgrade(self);
        let (surface, inside) = (root.clone(), column.clone());
        outside.connect_pressed(move |_, _, x, y| {
            let hit = surface.pick(x, y, gtk4::PickFlags::DEFAULT);
            let on_column = hit.is_some_and(|w| w == inside || w.is_ancestor(&inside));
            if let (false, Some(this)) = (on_column, weak.upgrade()) {
                this.close();
            }
        });
        root.add_controller(outside);
    }

    pub fn theme_changed(self: &Rc<Self>) {
        icons::show(&self.lens, None, "search", 24);
        self.show_back();
        self.render();
    }

    /// Through `wl-copy`, which keeps non-ASCII text intact after the window is gone.
    fn copy(&self, text: &str) {
        if !clipboard::set(text, false) {
            self.window.clipboard().set_text(text);
        }
    }

    pub fn is_open(&self) -> bool {
        self.window.is_visible()
    }

    pub fn close(&self) {
        self.close_menu();
        self.generation.set(self.generation.get() + 1);
        self.window.destroy();
    }

    pub fn set_query(&self, text: &str) {
        self.input.set_text(text);
        self.input.set_position(-1);
    }

    fn query(&self) -> String {
        self.input.text().trim().to_string()
    }

    fn query_changed(self: &Rc<Self>) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.failed.set(false);
        let query = self.query();
        let filter = self.filter.get();
        if let Some(view) = self.view.get() {
            self.searching.set(false);
            self.view_changed(view, generation);
            return;
        }
        let wanted = !query.is_empty()
            && !matches!(filter, Filter::Apps | Filter::Clipboard)
            && Color::parse(&query).is_none()
            && calc::evaluate(&query).is_none();
        self.searching.set(wanted);
        if wanted {
            self.state
                .borrow_mut()
                .files
                .retain(|item| catalog::matches(item, &query));
        } else {
            self.state.borrow_mut().files.clear();
        }
        self.state.borrow_mut().current = 0;
        self.render();
        if !wanted {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            let Some(this) = weak.upgrade() else { return };
            if this.generation.get() != generation {
                return;
            }
            glib::spawn_future_local(async move {
                let config = this.config.clone();
                let found =
                    gio::spawn_blocking(move || search::files(&query, filter, &config)).await;
                if this.generation.get() != generation {
                    return;
                }
                this.searching.set(false);
                match found {
                    Ok(Some(paths)) => {
                        let mut files: Vec<Item> = paths.iter().map(|p| catalog::file(p)).collect();
                        files.sort_by_key(|f| f.key.matches('/').count());
                        this.state.borrow_mut().files = files;
                    }
                    _ => this.failed.set(true),
                }
                this.render();
            });
        });
    }

    fn sections(&self) -> Vec<Section> {
        let query = self.query();
        if let Some(view) = self.view.get() {
            return self.view_sections(view, &query);
        }
        if self.filter.get() == Filter::Clipboard {
            return vec![(
                tr("Copied recently", "Copiados recentemente"),
                clips(&query),
            )];
        }
        if let Some(color) = Color::parse(&query) {
            let row = |(name, value): (&str, String)| {
                Item::value(Kind::Color, value.clone(), value, name.to_string())
            };
            return vec![(
                tr("Color", "Cor"),
                color.formats().into_iter().map(row).collect(),
            )];
        }
        if query.is_empty() {
            return catalog::browse(&self.apps, &self.usage.borrow());
        }
        let apps = match self.filter.get() {
            Filter::All | Filter::Apps => catalog::ranked(&self.apps, &self.usage.borrow(), &query),
            _ => Vec::new(),
        };
        let state = self.state.borrow();
        let of = |kind: Kind| {
            state
                .files
                .iter()
                .filter(|f| f.kind == kind)
                .cloned()
                .collect()
        };
        let mut sections = vec![
            (tr("Applications", "Aplicativos"), apps),
            (tr("Folders", "Pastas"), of(Kind::Folder)),
            (tr("Files", "Arquivos"), of(Kind::File)),
        ];
        if let Some(value) = calc::evaluate(&query) {
            let result = calc::format(value, text::portuguese());
            let item = Item::value(Kind::Calc, result.clone(), result, query.clone());
            sections.insert(0, (tr("Calculator", "Calculadora"), vec![item]));
        }
        if self.filter.get() == Filter::All {
            sections.push(self.web_section(&query));
        }
        if matches!(self.filter.get(), Filter::All | Filter::Apps) {
            let first_files = sections
                .iter()
                .position(|(title, _)| *title != tr("Applications", "Aplicativos"));
            let at = first_files.unwrap_or(sections.len());
            sections.insert(at, self.command_section(&query));
        }
        sections.retain(|(_, items)| !items.is_empty());
        sections
    }

    fn render_chips(self: &Rc<Self>) {
        clear(&self.chips);
        let history = self.filter.get() == Filter::Clipboard;
        let typing = history || !self.query().is_empty();
        self.chips.set_visible(typing && self.view.get().is_none());
        for filter in Filter::ALL {
            let chip = button("chip");
            chip.set_label(filter.label());
            if filter == self.filter.get() {
                chip.add_css_class("selected");
            }
            let weak = Rc::downgrade(self);
            chip.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.set_filter(filter);
                }
            });
            self.chips.append(&chip);
        }
    }

    fn set_filter(self: &Rc<Self>, filter: Filter) {
        self.filter.set(filter);
        self.state.borrow_mut().files.clear();
        self.query_changed();
    }

    fn render(self: &Rc<Self>) {
        self.close_menu();
        self.render_chips();
        if self.view.get() == Some(Extension::Json) {
            self.render_json();
            return;
        }
        clear(&self.content);
        let sections = self.sections();
        let mut items = Vec::new();
        let mut cells = Vec::new();
        let mut rows = Vec::new();

        if let Some(color) = Color::parse(&self.query())
            .filter(|_| self.filter.get() != Filter::Clipboard && self.view.get().is_none())
        {
            self.content.append(&preview(color));
        }
        for (index, (title, section)) in sections
            .into_iter()
            .filter(|(_, s)| !s.is_empty())
            .enumerate()
        {
            if index > 0 {
                self.content
                    .append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
            }
            self.content.append(&label(title, "section"));
            let columns = if section.first().is_some_and(|i| i.kind.is_value()) {
                1
            } else {
                COLUMNS
            };
            let grid = gtk4::Grid::new();
            grid.set_column_spacing(
                ((WIDTH - 32 - COLUMNS as i32 * CELL) / (COLUMNS as i32 - 1)) as u32,
            );
            grid.set_row_spacing(4);
            if columns > 1 {
                grid.set_halign(gtk4::Align::Start);
            }
            let origins = catalog::origins(&section);
            for (position, (item, origin)) in section.into_iter().zip(origins).enumerate() {
                if position % columns == 0 {
                    rows.push((items.len(), 0));
                }
                if let Some(row) = rows.last_mut() {
                    row.1 += 1;
                }
                let cell = match columns {
                    1 => self.row(&item, items.len()),
                    _ => self.cell(&item, origin.as_deref(), items.len()),
                };
                grid.attach(
                    &cell,
                    (position % columns) as i32,
                    (position / columns) as i32,
                    1,
                    1,
                );
                cells.push(cell);
                items.push(item);
            }
            self.content.append(&grid);
        }
        let split = (self.view.get() == Some(Extension::Case) && !items.is_empty())
            .then(|| self.split_for_preview());

        if items.is_empty() && !self.searching.get() {
            self.render_empty();
        }
        {
            let mut state = self.state.borrow_mut();
            state.current = state.current.min(items.len().saturating_sub(1));
            state.items = items;
            state.cells = cells;
            state.rows = rows;
            state.details = false;
            state.views.preview = split;
        }
        self.select(self.state_current());
    }

    fn render_empty(self: &Rc<Self>) {
        if let Some(view) = self.view.get() {
            self.render_view_empty(view);
            return;
        }
        let filter = self.filter.get();
        let empty = boxed(gtk4::Orientation::Vertical, 12, "");
        empty.set_margin_top(32);
        empty.set_margin_bottom(32);
        let message = match filter {
            Filter::Clipboard => tr(
                "Nothing copied since busca started",
                "Nada copiado desde que a busca abriu",
            )
            .to_string(),
            Filter::All => format!(
                "{} “{}”",
                tr("Nothing found for", "Nada encontrado para"),
                self.query()
            ),
            _ => format!(
                "{} {}",
                tr("No results in", "Nenhum resultado em"),
                filter.label()
            ),
        };
        let message = label(&message, "muted");
        message.set_xalign(0.5);
        message.set_ellipsize(pango::EllipsizeMode::Middle);
        empty.append(&message);
        if !matches!(filter, Filter::All | Filter::Clipboard) {
            let all = button("primary");
            all.set_label(tr("Show all", "Ver tudo"));
            all.set_halign(gtk4::Align::Center);
            let weak = Rc::downgrade(self);
            all.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.set_filter(Filter::All);
                }
            });
            empty.append(&all);
        }
        self.content.append(&empty);
    }

    fn cell(self: &Rc<Self>, item: &Item, origin: Option<&str>, index: usize) -> gtk4::Button {
        let cell = button("cell");
        cell.set_size_request(CELL, -1);
        let body = boxed(gtk4::Orientation::Vertical, 8, "");
        let picture = gtk4::Image::new();
        picture.set_pixel_size(48);
        let name = gtk4::Label::new(Some(&item.name));
        name.set_ellipsize(pango::EllipsizeMode::Middle);
        name.set_max_width_chars(1);
        name.set_hexpand(true);
        body.append(&picture);
        body.append(&name);
        if let Some(origin) = origin {
            let origin = gtk4::Label::new(Some(origin));
            origin.add_css_class("muted");
            origin.set_ellipsize(pango::EllipsizeMode::Start);
            origin.set_max_width_chars(1);
            origin.set_hexpand(true);
            origin.set_margin_top(-8);
            body.append(&origin);
        }
        cell.set_child(Some(&body));
        self.activate_on_click(&cell, index);

        let (art, glyph, target) = (item.art.clone(), item.glyph, picture.downgrade());
        glib::idle_add_local_once(move || {
            if let Some(picture) = target.upgrade() {
                icons::show(&picture, art.as_ref(), glyph, 48);
            }
        });

        cell
    }

    fn row(self: &Rc<Self>, item: &Item, index: usize) -> gtk4::Button {
        let cell = button("cell");
        cell.add_css_class("row");
        cell.set_hexpand(true);
        let narrow = self.view.get() == Some(Extension::Case);
        cell.set_size_request(
            if narrow {
                views::LIST_WIDTH
            } else {
                WIDTH - 32
            },
            -1,
        );
        let body = boxed(gtk4::Orientation::Horizontal, 12, "");
        let picture = gtk4::Image::new();
        if item.kind == Kind::Emoji {
            body.append(&label(&item.key, "emoji"));
        } else {
            body.append(&picture);
        }
        let first_line = item.name.trim().lines().next().unwrap_or_default();
        let name = label(&first_line.chars().take(200).collect::<String>(), "value");
        name.set_hexpand(true);
        name.set_ellipsize(pango::EllipsizeMode::End);
        name.set_max_width_chars(1);
        if item.kind == Kind::Calc {
            name.add_css_class("result");
        }
        body.append(&name);
        let detail = label(&item.description, "muted");
        detail.set_ellipsize(pango::EllipsizeMode::End);
        detail.set_max_width_chars(if narrow { 18 } else { 28 });
        body.append(&detail);
        cell.set_child(Some(&body));
        match Color::parse(&item.key).filter(|_| item.kind == Kind::Clip) {
            Some(color) => swatch_into(&picture, color, 18),
            None if item.kind == Kind::Emoji => {}
            None => icons::show(&picture, None, item.glyph, 18),
        }
        self.activate_on_click(&cell, index);
        cell
    }

    fn activate_on_click(self: &Rc<Self>, cell: &gtk4::Button, index: usize) {
        let weak = Rc::downgrade(self);
        cell.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.select(index);
                this.run(Action::Open);
            }
        });
        let secondary = gtk4::GestureClick::new();
        secondary.set_button(gdk::BUTTON_SECONDARY);
        let weak = Rc::downgrade(self);
        secondary.connect_pressed(move |_, _, _, _| {
            if let Some(this) = weak.upgrade() {
                this.select(index);
                this.open_menu();
            }
        });
        cell.add_controller(secondary);
    }

    fn state_current(&self) -> usize {
        self.state.borrow().current
    }

    fn selected(&self) -> Option<Item> {
        let state = self.state.borrow();
        state.items.get(state.current).cloned()
    }

    fn select(&self, index: usize) {
        {
            let mut state = self.state.borrow_mut();
            if let Some(old) = state.cells.get(state.current) {
                old.remove_css_class("selected");
            }
            state.current = index;
            if let Some(cell) = state.cells.get(index) {
                cell.add_css_class("selected");
                let adjustment = self.scroll.vadjustment();
                if state
                    .rows
                    .first()
                    .is_some_and(|&(first, len)| index < first + len)
                {
                    adjustment.set_value(0.0);
                } else if let Some(bounds) = cell.compute_bounds(&self.content) {
                    let (top, bottom) = (
                        f64::from(bounds.y()),
                        f64::from(bounds.y() + bounds.height()),
                    );
                    adjustment.clamp_page(top, bottom);
                }
            }
        }
        self.update_preview();
        self.update_bar();
        self.update_footer(None);
    }

    fn update_bar(&self) {
        let typed = self.input.text().to_string();
        if self.view.get().is_some() {
            self.ghost.set_text("");
            self.best.set_paintable(gdk::Paintable::NONE);
            return;
        }
        let color = Color::parse(&typed);
        if let Some(color) = color {
            self.ghost.set_text("");
            swatch_into(&self.best, color, 32);
            return;
        }
        let item = self
            .selected()
            .filter(|i| !typed.is_empty() && !matches!(i.kind, Kind::Clip | Kind::Web));
        let Some(item) = item else {
            self.ghost.set_text("");
            self.best.set_paintable(gdk::Paintable::NONE);
            return;
        };
        let completes = item.name.to_lowercase().starts_with(&typed.to_lowercase());
        let rest: String = item.name.chars().skip(typed.chars().count()).collect();
        let hint = if item.kind == Kind::Calc {
            format!(" = {}", item.name)
        } else if completes {
            format!("{rest} — {}", item.description)
        } else {
            format!(" — {}", item.name)
        };
        let (width, _) = self.input.create_pango_layout(Some(&typed)).pixel_size();
        self.ghost.set_margin_start(width + 2);
        self.ghost.set_text(&hint);
        icons::show(&self.best, item.art.as_ref(), item.glyph, 32);
    }

    fn update_footer(&self, notice: Option<(&str, bool)>) {
        let failed = self.failed.get();
        let (text, danger) = match notice {
            Some((text, danger)) => (text.to_string(), danger),
            None if failed => (
                tr("Could not search files", "Não foi possível buscar arquivos").into(),
                true,
            ),
            None if self.searching.get() => {
                (tr("Searching files…", "Buscando arquivos…").into(), false)
            }
            None => {
                let path = self
                    .selected()
                    .filter(|i| matches!(i.kind, Kind::File | Kind::Folder))
                    .map(|i| shown_path(&i));
                (path.unwrap_or_default(), false)
            }
        };
        self.status.set_text(&text);
        if danger {
            self.status.add_css_class("danger");
        } else {
            self.status.remove_css_class("danger");
        }
        self.retry.set_visible(failed);
        self.hint.set_visible(!failed);
        let kind = self.selected().map(|i| i.kind);
        let copies = matches!(
            kind,
            Some(Kind::Calc | Kind::Color | Kind::Clip | Kind::Case | Kind::Secret)
        );
        let hint = if let Some(hint) = self.view_hint() {
            hint
        } else if self.state.borrow().details {
            tr("Esc back", "Esc voltar")
        } else if copies {
            tr("Enter copy", "Enter copiar")
        } else if self.query().is_empty() {
            tr("Ctrl+H clipboard", "Ctrl+H copiados")
        } else {
            tr("Ctrl+K actions", "Ctrl+K ações")
        };
        self.hint.set_text(hint);
    }

    fn move_by(&self, step: isize) {
        let count = self.state.borrow().items.len();
        if count == 0 {
            return;
        }
        let next = self
            .state_current()
            .saturating_add_signed(step)
            .min(count - 1);
        self.select(next);
    }

    fn move_row(&self, step: isize) {
        let next = {
            let state = self.state.borrow();
            let Some(row) = state
                .rows
                .iter()
                .position(|(first, len)| (*first..first + len).contains(&state.current))
            else {
                return;
            };
            let Some(&(first, len)) = row.checked_add_signed(step).and_then(|r| state.rows.get(r))
            else {
                return;
            };
            first + (state.current - state.rows[row].0).min(len - 1)
        };
        self.select(next);
    }

    fn cycle_filter(self: &Rc<Self>, step: isize) {
        let count = Filter::ALL.len() as isize;
        let index = Filter::ALL
            .iter()
            .position(|f| *f == self.filter.get())
            .unwrap_or(0) as isize;
        self.set_filter(Filter::ALL[(index + step).rem_euclid(count) as usize]);
    }

    fn key(self: &Rc<Self>, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        if self.state.borrow().menu.is_some() {
            return glib::Propagation::Proceed;
        }
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let at_end = self.input.position() == i32::from(self.input.text_length());
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
        if let Some(handled) = self.view_key(key, modifiers) {
            return handled;
        }
        match key {
            gdk::Key::Escape if self.state.borrow().details => self.render(),
            gdk::Key::Escape if !self.input.text().is_empty() => self.set_query(""),
            gdk::Key::Escape if self.filter.get() == Filter::Clipboard => {
                self.set_filter(Filter::All)
            }
            gdk::Key::h if control => self.enter(Extension::Clipboard),
            gdk::Key::d if control => self.run(Action::Remove),
            gdk::Key::Escape => self.close(),
            gdk::Key::k if control => self.open_menu(),
            gdk::Key::e if control => self.run(Action::Edit),
            gdk::Key::i if control => self.run(Action::Info),
            gdk::Key::c if control && self.input.selection_bounds().is_none() => {
                self.run(Action::Copy)
            }
            gdk::Key::Tab if control => self.cycle_filter(1),
            gdk::Key::ISO_Left_Tab if control => self.cycle_filter(-1),
            gdk::Key::Tab => {
                if let Some(item) = self.selected().filter(|_| !self.query().is_empty()) {
                    self.set_query(&item.name);
                }
            }
            _ if enter && control => self.run(Action::Reveal),
            _ if enter => self.run(Action::Open),
            gdk::Key::Down => self.move_row(1),
            gdk::Key::Up => self.move_row(-1),
            gdk::Key::Right if at_end => self.move_by(1),
            gdk::Key::Left if at_end && self.state_current() > 0 => self.move_by(-1),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    fn close_menu(&self) {
        let menu = self.state.borrow_mut().menu.take();
        if let Some(menu) = menu {
            menu.popdown();
            menu.unparent();
        }
    }

    fn open_menu(self: &Rc<Self>) {
        self.close_menu();
        let Some(item) = self.selected() else { return };
        let Some(cell) = self.state.borrow().cells.get(self.state_current()).cloned() else {
            return;
        };
        let list = boxed(gtk4::Orientation::Vertical, 2, "");
        for action in Action::available(&item) {
            let (title, keys, glyph) = action.describe(item.kind);
            let row = boxed(gtk4::Orientation::Horizontal, 12, "");
            let picture = gtk4::Image::new();
            let title = label(title, "title");
            title.set_hexpand(true);
            row.append(&picture);
            row.append(&title);
            row.append(&label(keys, "keys"));
            let entry = gtk4::Button::new();
            entry.set_child(Some(&row));
            entry.set_size_request(240, -1);
            list.append(&entry);
            icons::show(&picture, None, glyph, 18);
            let weak = Rc::downgrade(self);
            entry.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.close_menu();
                    this.run(action);
                }
            });
        }
        let menu = gtk4::Popover::new();
        menu.add_css_class("actions");
        menu.set_has_arrow(false);
        menu.set_child(Some(&list));
        menu.set_parent(&cell);
        let weak = Rc::downgrade(self);
        menu.connect_closed(move |_| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(this) = weak.upgrade() {
                    this.close_menu();
                    this.input.grab_focus_without_selecting();
                }
            });
        });
        self.state.borrow_mut().menu = Some(menu.clone());
        menu.popup();
        list.child_focus(gtk4::DirectionType::TabForward);
    }

    fn run(self: &Rc<Self>, action: Action) {
        let Some(item) = self.selected() else { return };
        if !Action::available(&item).contains(&action) {
            return;
        }
        if matches!(item.kind, Kind::File | Kind::Folder) && !Path::new(&item.key).exists() {
            self.update_footer(Some((
                tr("This file no longer exists", "Esse arquivo não existe mais"),
                true,
            )));
            return;
        }
        if !matches!(item.kind, Kind::App | Kind::File | Kind::Folder)
            && self.run_view(&item, action)
        {
            return;
        }
        if item.kind.is_value() {
            if action == Action::Remove {
                HISTORY.with_borrow_mut(|history| history.remove(item.id));
                self.render();
            } else {
                self.copy(&item.key);
                self.close();
            }
            return;
        }
        let uri = gio::File::for_path(&item.key).uri();
        let outcome: Result<(), glib::Error> = match action {
            Action::Open if item.kind == Kind::App => self.launch(&item),
            Action::Edit => edit(&item, &self.config),
            Action::Open => gio::AppInfo::launch_default_for_uri(&uri, Some(&launch_context())),
            Action::Reveal => gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
                .and_then(|bus| {
                    bus.call_sync(
                        Some("org.freedesktop.FileManager1"),
                        "/org/freedesktop/FileManager1",
                        "org.freedesktop.FileManager1",
                        "ShowItems",
                        Some(&(vec![uri.to_string()], "").to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        3000,
                        gio::Cancellable::NONE,
                    )
                    .map(drop)
                }),
            Action::Copy => {
                self.copy(&item.key);
                self.update_footer(Some((tr("Path copied", "Caminho copiado"), false)));
                return;
            }
            Action::Remove
            | Action::Insert
            | Action::CopyUrl
            | Action::AiSearch
            | Action::UseAsText
            | Action::Pin
            | Action::Regenerate => return,
            Action::Info => {
                self.show_details(&item);
                return;
            }
        };
        match outcome {
            Ok(()) => self.close(),
            Err(error) => {
                eprintln!("busca: {error}");
                self.update_footer(Some((tr("Could not open", "Não foi possível abrir"), true)));
            }
        }
    }

    fn launch(&self, item: &Item) -> Result<(), glib::Error> {
        let failed =
            || glib::Error::new(gio::IOErrorEnum::Failed, "application could not be started");
        let app = gio_unix::DesktopAppInfo::new(&item.key).ok_or_else(failed)?;
        self.usage.borrow_mut().record(&item.key);
        if !app.boolean("Terminal") {
            return app.launch(&[], Some(&launch_context()));
        }
        let line = app.commandline().ok_or_else(failed)?;
        let words = line.to_string_lossy().into_owned();
        let command = words.split_whitespace().filter(|w| !w.starts_with('%'));
        in_terminal(&self.config, &catalog::home(), command)
    }

    fn show_details(&self, item: &Item) {
        let Ok(metadata) = std::fs::metadata(&item.key) else {
            self.update_footer(Some((
                tr("Could not read the file", "Não foi possível ler o arquivo"),
                true,
            )));
            return;
        };
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|since| glib::DateTime::from_unix_local(since.as_secs() as i64).ok())
            .and_then(|date| date.format(tr("%Y-%m-%d %H:%M", "%d/%m/%Y %H:%M")).ok())
            .map_or_else(|| "—".to_string(), |text| text.to_string());
        let size = if metadata.is_dir() {
            "—".to_string()
        } else {
            readable_size(metadata.len())
        };

        clear(&self.content);
        let grid = gtk4::Grid::new();
        grid.set_column_spacing(16);
        grid.set_row_spacing(12);
        grid.set_margin_top(24);
        grid.set_margin_bottom(24);
        let rows = [
            (tr("Name", "Nome"), item.name.clone()),
            (tr("Kind", "Tipo"), item.description.clone()),
            (tr("Size", "Tamanho"), size),
            (tr("Modified", "Modificado"), modified),
            (tr("Path", "Caminho"), shown_path(item)),
        ];
        for (row, (name, value)) in rows.into_iter().enumerate() {
            let name = label(name, "muted");
            name.set_xalign(1.0);
            name.set_width_chars(12);
            let value = label(&value, "value");
            value.set_wrap(true);
            value.set_wrap_mode(pango::WrapMode::WordChar);
            value.set_max_width_chars(50);
            grid.attach(&name, 0, row as i32, 1, 1);
            grid.attach(&value, 1, row as i32, 1, 1);
        }
        self.content.append(&grid);
        {
            let mut state = self.state.borrow_mut();
            state.details = true;
            state.cells.clear();
        }
        self.update_footer(None);
    }
}
