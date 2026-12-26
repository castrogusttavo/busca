# Changelog

## 3.0.0

Commands: busca grows screens of its own.

### Added

- **Emoji search** in English and Portuguese; `Enter` types it into the focused app (with `wtype`) and copies it.
- **Change case**: 14 styles with a preview, pinned and recent ones first. Converts what you type or what you last copied.
- **Password generator** backed by the kernel's random source. Copies are marked sensitive, so the history never keeps them.
- **Web search** in your default browser, with suggestions and an AI mode shortcut. A web row also appears under every search.
- **JSON formatter**: format, minify or view with colors, keeping key order and number spelling.
- **Pomodoro** timer with a waybar module.
- **My IP** and **Lorem ipsum** commands that copy straight to the clipboard (`lorem 3` for three paragraphs).
- Commands found by name in the search, and `busca emoji`, `busca case`, … to bind them to keys.
- `search_url`, `suggestions`, `pomodoro` and `language` settings.

### Fixed

- Copying non-ASCII text could produce escaped bytes; copies now go through `wl-copy`.

### Network

busca stays offline except for two commands you trigger: **My IP** asks `api.ipify.org`, and **Web search** sends what you type *in that screen* to Google for suggestions (`suggestions = off` disables it).

## 2.0.0

- Calculator, color converter and an in-memory clipboard history.

## 1.0.0

- Apps, files and folders, with actions, light and dark themes and configuration.
