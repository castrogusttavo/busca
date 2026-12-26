mod calc;
mod catalog;
mod clipboard;
mod color;
mod config;
mod ext;
mod icons;
mod search;
mod text;
mod ui;

use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
};

use gtk4::{gdk, gio, glib, prelude::*};

use crate::{
    config::Config,
    ext::{Extension, pomodoro},
};

// GTK 4.24 asks the compositor for its own, empty blur region, which overrides compositor blur rules
pub const OWN_ENVIRONMENT: [(&str, &str); 2] = [
    ("GSK_RENDERER", "cairo"),
    ("GDK_WAYLAND_DISABLE", "ext_background_effect_manager_v1"),
];

const APP_ID: &str = "io.github.castrogusttavo.busca";

const HELP: &str = "busca — a glass launcher for Wayland

Usage:
  busca              show or hide
  busca --daemon     start in the background
  busca search TEXT  show with TEXT typed
  busca clipboard    show the clipboard history
  busca emoji        open a command: also case, password, web, json, pomodoro
  busca ip           copy your public IP
  busca pomodoro focus|short|long|toggle|reset|status
  busca quit         stop the background process

Config: ~/.config/busca/config and ~/.config/busca/style.css
https://github.com/castrogusttavo/busca";

type Current = Rc<RefCell<Option<Rc<ui::Launcher>>>>;

fn apply_theme(provider: &gtk4::CssProvider) {
    let light = Config::load().light();
    let overrides = if light {
        include_str!("../themes/light.css")
    } else {
        ""
    };
    let dark = include_str!("../themes/dark.css");
    let own = std::fs::read_to_string(config::directory().join("style.css")).unwrap_or_default();
    provider.load_from_data(&[dark, overrides, include_str!("style.css"), &own].concat());
    icons::use_light_glyphs(light);
}

pub fn notify(title: &str, body: &str) {
    let sent = std::process::Command::new("notify-send")
        .args(["--app-name", "busca", "--", title, body])
        .spawn();
    match sent {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => eprintln!("busca: {title}: {body} ({error})"),
    }
}

/// Timer commands only touch its file, so the bar can poll without starting GTK.
fn pomodoro_command(action: &str) -> bool {
    let now = pomodoro::now();
    let timer = pomodoro::load();
    match action {
        "status" => println!("{}", pomodoro::status(timer, now)),
        "toggle" => pomodoro::save(timer.map(|t| t.toggled(now))),
        "reset" => pomodoro::save(None),
        _ => {
            let Some(phase) = pomodoro::Phase::from_id(action) else {
                return false;
            };
            let minutes = Config::load().pomodoro[phase as usize];
            pomodoro::save(Some(pomodoro::Timer::start(phase, minutes * 60, now)));
        }
    }
    true
}

fn finish_pomodoro() {
    let Some(timer) = pomodoro::load() else {
        return;
    };
    if !timer.paused && timer.left(pomodoro::now()) == 0 {
        pomodoro::save(None);
        notify(
            timer.phase.title(),
            text::tr("Time is up", "O tempo acabou"),
        );
    }
}

fn main() -> glib::ExitCode {
    let mut arguments = std::env::args().skip(1);
    if arguments.next().as_deref() == Some("pomodoro")
        && arguments.next().is_some_and(|a| pomodoro_command(&a))
    {
        return glib::ExitCode::SUCCESS;
    }
    match std::env::args().nth(1).as_deref() {
        Some("-h" | "--help") => {
            println!("{HELP}");
            return glib::ExitCode::SUCCESS;
        }
        Some("-V" | "--version") => {
            println!("busca {}", env!("CARGO_PKG_VERSION"));
            return glib::ExitCode::SUCCESS;
        }
        _ => {}
    }
    for (name, value) in OWN_ENVIRONMENT {
        if std::env::var_os(name).is_none() {
            // SAFETY: nothing else runs yet, so no thread can be reading the environment
            unsafe { std::env::set_var(name, value) };
        }
    }
    let app = gtk4::Application::new(Some(APP_ID), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    let current = Current::default();
    let provider: Rc<OnceCell<gtk4::CssProvider>> = Rc::default();

    let (startup_provider, open_launcher) = (provider.clone(), current.clone());
    let settings: RefCell<Option<gio::Settings>> = RefCell::default();
    let watcher: Rc<RefCell<Option<std::process::Child>>> = Rc::default();
    let startup_watcher = watcher.clone();
    app.connect_shutdown(move |_| {
        if let Some(mut child) = watcher.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    });
    app.connect_startup(move |app| {
        let style = startup_provider.get_or_init(gtk4::CssProvider::new).clone();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &style,
                gtk4::STYLE_PROVIDER_PRIORITY_USER,
            );
        }
        std::mem::forget(app.hold());
        glib::timeout_add_seconds_local(1, || {
            finish_pomodoro();
            glib::ControlFlow::Continue
        });
        startup_watcher.replace(clipboard::watch());
        if let Some(system) = config::system_settings() {
            let (style, open_launcher) = (style.clone(), open_launcher.clone());
            system.connect_changed(Some("color-scheme"), move |_, _| {
                apply_theme(&style);
                let launcher = open_launcher.borrow().clone();
                if let Some(launcher) = launcher.filter(|l| l.is_open()) {
                    launcher.theme_changed();
                }
            });
            // GSettings only reports changes for keys that have been read
            let _ = system.string("color-scheme");
            settings.replace(Some(system));
        }
    });
    app.connect_command_line(move |app, line| {
        let args: Vec<String> = line
            .arguments()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let open = current.borrow().as_ref().filter(|l| l.is_open()).cloned();
        let show = || {
            apply_theme(provider.get_or_init(gtk4::CssProvider::new));
            let launcher = ui::Launcher::open(app);
            current.replace(Some(launcher.clone()));
            launcher
        };
        match args.get(1).map(String::as_str) {
            Some("--daemon") => {}
            Some("quit") => app.quit(),
            Some("search") => open.unwrap_or_else(show).set_query(&args[2..].join(" ")),
            Some(name) => {
                if let Some(extension) = Extension::from_id(name) {
                    if extension.is_instant() {
                        ui::run_instant(extension, 1);
                    } else {
                        open.unwrap_or_else(show).enter(extension);
                    }
                }
            }
            None => match open {
                Some(launcher) => launcher.close(),
                None => {
                    show();
                }
            },
        }
        glib::ExitCode::SUCCESS
    });
    app.run()
}
