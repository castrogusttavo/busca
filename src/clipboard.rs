//! Text clipboard history, kept only in this process's memory.

use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    time::Instant,
};

use gtk4::{gio, glib};

const LIMIT: usize = 100;
const ENTRY_BYTES: usize = 200_000;

#[derive(Clone)]
pub struct Entry {
    pub id: u64,
    pub text: String,
    pub copied: Instant,
}

#[derive(Default)]
pub struct History {
    entries: VecDeque<Entry>,
    next: u64,
}

impl History {
    pub fn push(&mut self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        self.entries.retain(|entry| entry.text != text);
        self.next += 1;
        self.entries.push_front(Entry {
            id: self.next,
            text,
            copied: Instant::now(),
        });
        self.entries.truncate(LIMIT);
    }

    pub fn remove(&mut self, id: u64) {
        self.entries.retain(|entry| entry.id != id);
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }
}

/// Copies through `wl-copy`, which works without a focused window.
pub fn set(text: &str, sensitive: bool) -> bool {
    let mut command = Command::new("wl-copy");
    if sensitive {
        command.arg("--sensitive");
    }
    command.stdin(Stdio::piped()).stdout(Stdio::null());
    let copied = command.spawn().and_then(|mut child| {
        if let Some(mut input) = child.stdin.take() {
            input.write_all(text.as_bytes())?;
        }
        child.wait()
    });
    copied.is_ok_and(|status| status.success())
}

thread_local! {
    pub static HISTORY: RefCell<History> = RefCell::default();
}

// wl-paste marks what password managers copy as sensitive; setpriv ends it together with busca
const ON_COPY: &str = r#"[ "$CLIPBOARD_STATE" = sensitive ] && exit 0; head -c "$0"; printf '\0'"#;

/// Starts recording. Returns the watcher so it can be stopped on quit.
pub fn watch() -> Option<Child> {
    let mut child = Command::new("setpriv")
        .args([
            "--pdeathsig",
            "TERM",
            "wl-paste",
            "--type",
            "text",
            "--watch",
            "sh",
            "-c",
            ON_COPY,
        ])
        .arg(ENTRY_BYTES.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .inspect_err(|error| eprintln!("busca: clipboard history is off: {error}"))
        .ok()?;
    let mut output = BufReader::new(child.stdout.take()?);
    glib::spawn_future_local(async move {
        loop {
            let read = gio::spawn_blocking(move || {
                let mut entry = Vec::new();
                let size = output.read_until(0, &mut entry).unwrap_or(0);
                entry.pop();
                (output, size, entry)
            })
            .await;
            let Ok((reader, size, entry)) = read else {
                break;
            };
            if size == 0 {
                break;
            }
            output = reader;
            HISTORY.with_borrow_mut(|history| {
                history.push(String::from_utf8_lossy(&entry).into_owned())
            });
        }
    });
    Some(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_newest_first_without_repeats() {
        let mut history = History::default();
        for text in ["a", "b", "  ", "a"] {
            history.push(text.into());
        }
        let texts: Vec<&str> = history.entries().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["a", "b"]);
        for n in 0..500 {
            history.push(n.to_string());
        }
        assert_eq!(history.entries().count(), LIMIT);
    }
}
