//! A timer kept in a small file, so the bar can read it without talking to the daemon.

use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::text::tr;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Focus,
    Short,
    Long,
}

impl Phase {
    pub const ALL: [Phase; 3] = [Phase::Focus, Phase::Short, Phase::Long];

    pub fn id(self) -> &'static str {
        match self {
            Phase::Focus => "focus",
            Phase::Short => "short",
            Phase::Long => "long",
        }
    }

    pub fn from_id(id: &str) -> Option<Phase> {
        Phase::ALL.into_iter().find(|phase| phase.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            Phase::Focus => tr("Focus", "Foco"),
            Phase::Short => tr("Short break", "Pausa curta"),
            Phase::Long => tr("Long break", "Pausa longa"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Timer {
    pub phase: Phase,
    /// Seconds left while paused; the end as a Unix time while running.
    pub value: u64,
    pub paused: bool,
}

impl Timer {
    pub fn start(phase: Phase, seconds: u64, now: u64) -> Timer {
        Timer {
            phase,
            value: now + seconds,
            paused: false,
        }
    }

    pub fn left(&self, now: u64) -> u64 {
        if self.paused {
            self.value
        } else {
            self.value.saturating_sub(now)
        }
    }

    pub fn toggled(self, now: u64) -> Timer {
        Timer {
            value: if self.paused {
                now + self.value
            } else {
                self.left(now)
            },
            paused: !self.paused,
            ..self
        }
    }

    fn parse(text: &str) -> Option<Timer> {
        let mut fields = text.split_whitespace();
        Some(Timer {
            phase: Phase::from_id(fields.next()?)?,
            value: fields.next()?.parse().ok()?,
            paused: fields.next()? == "paused",
        })
    }

    fn line(&self) -> String {
        let state = if self.paused { "paused" } else { "running" };
        format!("{} {} {state}\n", self.phase.id(), self.value)
    }
}

pub fn clock(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn path() -> PathBuf {
    let runtime =
        std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    runtime.join("busca-pomodoro")
}

pub fn load() -> Option<Timer> {
    Timer::parse(&fs::read_to_string(path()).ok()?)
}

pub fn save(timer: Option<Timer>) {
    let written = match timer {
        Some(timer) => fs::write(path(), timer.line()),
        None => match fs::remove_file(path()) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    };
    if let Err(error) = written {
        eprintln!("busca: could not save the timer: {error}");
    }
}

/// What a waybar `custom` module shows; empty text hides it.
pub fn status(timer: Option<Timer>, now: u64) -> String {
    let Some(timer) = timer else {
        return r#"{"text":""}"#.to_string();
    };
    let class = if timer.paused {
        "paused"
    } else {
        timer.phase.id()
    };
    let icon = if timer.paused { "⏸" } else { "◔" };
    serde_json::json!({
        "text": format!("{icon} {}", clock(timer.left(now))),
        "class": class,
        "tooltip": timer.phase.title(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_and_resumes_without_losing_time() {
        let timer = Timer::start(Phase::Focus, 1500, 1000);
        assert_eq!(timer.left(1100), 1400);
        let paused = timer.toggled(1100);
        assert_eq!(paused.left(9999), 1400);
        assert_eq!(paused.toggled(2000).left(2000), 1400);
        assert_eq!(Timer::parse(&paused.line()), Some(paused));
        assert_eq!(clock(1500), "25:00");
        assert!(status(None, 0).contains(r#""text":"""#));
    }
}
