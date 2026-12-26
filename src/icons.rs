use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    path::PathBuf,
};

use gtk4::{
    gdk,
    gdk_pixbuf::{Pixbuf, PixbufLoader},
    gio, glib,
    prelude::*,
};

const DECODERS: usize = 2;

type Key = (PathBuf, i32);

struct Job {
    image: glib::WeakRef<gtk4::Image>,
    key: Key,
    glyph: String,
}

thread_local! {
    static CACHE: RefCell<HashMap<Key, gdk::Texture>> = RefCell::default();
    static GLYPHS: RefCell<HashMap<(String, i32, bool), gdk::Texture>> = RefCell::default();
    static QUEUE: RefCell<VecDeque<Job>> = RefCell::default();
    static BUSY: Cell<usize> = Cell::default();
    static LIGHT: Cell<bool> = Cell::default();
}

pub fn use_light_glyphs(light: bool) {
    LIGHT.set(light);
}

pub fn light() -> bool {
    LIGHT.get()
}

fn embedded(name: &str) -> &'static str {
    macro_rules! glyph {
        ($($name:literal)*) => {
            match name {
                $($name => include_str!(concat!("../assets/icons/", $name, ".svg")),)*
                _ => include_str!("../assets/icons/file.svg"),
            }
        };
    }
    glyph!(
        "alert" "back" "calc" "case" "checked" "clipboard" "code" "color" "copy" "doc" "emoji"
        "file" "folder" "folder-open" "image" "info" "ip" "json" "lorem" "music" "open" "password"
        "pause" "pdf" "pin" "play" "pomodoro" "refresh" "search" "stop" "trash" "unchecked"
        "video" "web" "zip"
    )
}

fn render_glyph(name: &str, pixels: i32) -> Option<gdk::Texture> {
    let own = glib::user_data_dir().join(format!("busca/icons/{name}.svg"));
    let svg = std::fs::read_to_string(own).unwrap_or_else(|_| embedded(name).to_string());
    let color = if LIGHT.get() { "#2c2c2e" } else { "#ffffff" };
    let loader = PixbufLoader::new();
    loader.set_size(pixels, pixels);
    loader
        .write(svg.replace("currentColor", color).as_bytes())
        .ok()?;
    loader.close().ok()?;
    Some(gdk::Texture::for_pixbuf(&loader.pixbuf()?))
}

fn source(icon: &gio::Icon, size: i32, scale: i32) -> Option<PathBuf> {
    if let Some(file) = icon.downcast_ref::<gio::FileIcon>() {
        return file.file().path();
    }
    let theme = gtk4::IconTheme::for_display(&gdk::Display::default()?);
    let found = theme.lookup_by_gicon(
        icon,
        size,
        scale,
        gtk4::TextDirection::Ltr,
        gtk4::IconLookupFlags::empty(),
    );
    found.file()?.path()
}

fn decode(key: &Key) -> Option<gdk::Texture> {
    let pixbuf = Pixbuf::from_file_at_scale(&key.0, key.1, key.1, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&pixbuf))
}

fn cached(key: &Key) -> Option<gdk::Texture> {
    CACHE.with_borrow(|cache| cache.get(key).cloned())
}

fn remember(key: Key, texture: &gdk::Texture) {
    CACHE.with_borrow_mut(|cache| cache.insert(key, texture.clone()));
}

fn glyph_texture(name: &str, pixels: i32) -> Option<gdk::Texture> {
    let key = (name.to_string(), pixels, LIGHT.get());
    if let Some(texture) = GLYPHS.with_borrow(|cache| cache.get(&key).cloned()) {
        return Some(texture);
    }
    let texture = render_glyph(name, pixels)?;
    GLYPHS.with_borrow_mut(|cache| cache.insert(key, texture.clone()));
    Some(texture)
}

fn wanted(key: &Key) -> String {
    format!("{}@{}", key.0.display(), key.1)
}

fn drain() {
    if BUSY.get() >= DECODERS {
        return;
    }
    BUSY.set(BUSY.get() + 1);
    glib::spawn_future_local(async {
        while let Some(job) = QUEUE.with_borrow_mut(VecDeque::pop_front) {
            let Some(image) = job
                .image
                .upgrade()
                .filter(|i| i.widget_name() == wanted(&job.key))
            else {
                continue;
            };
            let key = job.key.clone();
            let texture = match cached(&key) {
                Some(texture) => Some(texture),
                None => gio::spawn_blocking(move || decode(&key))
                    .await
                    .ok()
                    .flatten(),
            };
            if image.widget_name() != wanted(&job.key) {
                continue;
            }
            match texture {
                Some(texture) => {
                    image.set_paintable(Some(&texture));
                    remember(job.key, &texture);
                }
                None => image.set_paintable(glyph_texture(&job.glyph, job.key.1).as_ref()),
            }
        }
        BUSY.set(BUSY.get() - 1);
    });
}

pub fn show(image: &gtk4::Image, art: Option<&gio::Icon>, glyph: &str, size: i32) {
    let scale = image.scale_factor();
    image.set_pixel_size(size);
    let pixels = size * scale;
    let Some(key) = art
        .and_then(|icon| source(icon, size, scale))
        .map(|path| (path, pixels))
    else {
        image.set_widget_name("");
        image.set_paintable(glyph_texture(glyph, pixels).as_ref());
        return;
    };
    image.set_widget_name(&wanted(&key));
    if let Some(texture) = cached(&key) {
        image.set_paintable(Some(&texture));
        return;
    }
    image.set_paintable(gdk::Paintable::NONE);
    let job = Job {
        image: image.downgrade(),
        key,
        glyph: glyph.to_string(),
    };
    QUEUE.with_borrow_mut(|queue| queue.push_back(job));
    drain();
}
