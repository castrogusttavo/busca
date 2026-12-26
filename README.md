<h1 align="center">busca</h1>

<p align="center">
  A light, glass launcher for Wayland.<br>
  Apps, files, emoji, clipboard, passwords, JSON, pomodoro and more, written in Rust.
</p>

<p align="center">
  <a href="https://github.com/castrogusttavo/busca/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/castrogusttavo/busca/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/castrogusttavo/busca/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/castrogusttavo/busca"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center"><img src="docs/img/apps.png" alt="busca showing installed apps grouped by category" width="640"></p>

[Website](https://castrogusttavo.github.io/busca/) · If you like it, **leave a star**. It is how other people find it.

## What it does

- **Apps** grouped by category, with the ones you use most first.
- **Files and folders** as you type, with filters for documents, images and PDFs.
  Open them, open them in your editor, show them in the file manager or copy the path.
- **Calculator**: type `1280*3/4`, `200*15%` or `sqrt(2)^2` and press Enter to copy.
- **Colors**: type `#FF6363`, `rgb()`, `hsl()` or `oklch()` and get HEX, RGB, HSL,
  HSV, OKLCH, OKLAB, CMYK and linear RGB.
- **Clipboard history** for text, kept in memory only. Nothing is written to disk,
  a restart clears it, and what password managers mark as sensitive is skipped.
- **Commands** that open their own screen, found by typing their name:

  | Command | What it does |
  | --- | --- |
  | Emoji | Search in English or Portuguese, `Enter` types it into the focused app |
  | Change case | camel, snake, kebab, CONSTANT, Title and nine more, with a preview |
  | Password | Random passwords, never kept in the history |
  | Web search | Suggestions, opened in your default browser |
  | Format JSON | Format, minify or view with colors |
  | Pomodoro | Focus and breaks, shown in waybar |
  | My IP | Copies your public address and tells you the local one |
  | Lorem ipsum | Copies placeholder text, `lorem 3` for three paragraphs |

- **Light and dark**, following your system, even while it is open.
- English and Portuguese, chosen by your locale.

| Colors | Light theme |
| --- | --- |
| <img src="docs/img/color.png" alt="Color converter in the dark theme" width="400"> | <img src="docs/img/light.png" alt="Color converter in the light theme" width="400"> |

| Calculator | Clipboard |
| --- | --- |
| <img src="docs/img/calc.png" alt="Calculator result" width="400"> | <img src="docs/img/clipboard.png" alt="Clipboard history list" width="400"> |

| Emoji | Change case |
| --- | --- |
| <img src="docs/img/emoji.png" alt="Emoji search" width="400"> | <img src="docs/img/case.png" alt="Change case with preview" width="400"> |

| Web search | Format JSON |
| --- | --- |
| <img src="docs/img/web.png" alt="Web search suggestions" width="400"> | <img src="docs/img/json.png" alt="JSON formatter" width="400"> |

| Password | Pomodoro |
| --- | --- |
| <img src="docs/img/password.png" alt="Password generator" width="400"> | <img src="docs/img/pomodoro.png" alt="Pomodoro timer" width="400"> |

## Light

The binary is about 1.3 MB and the daemon sat at about 20 MB of memory (PSS) on the
author's machine, measured before any command was opened. No Electron, no web view, no plugin runtime: Rust and GTK4.

## Install

busca needs a Wayland compositor with `wlr-layer-shell`, such as Hyprland, Sway,
niri or river. It does **not** run on GNOME. It is used daily on Hyprland, tested on
Sway, and built and unit-tested on Arch, Fedora and Debian.

[Releases](https://github.com/castrogusttavo/busca/releases) carry prebuilt x86_64 binaries.

**1. Dependencies**

```sh
# Arch
sudo pacman -S --needed gtk4 gtk4-layer-shell fd wl-clipboard curl libnotify noto-fonts-emoji wtype
# Fedora
sudo dnf install gtk4-devel gtk4-layer-shell-devel fd-find wl-clipboard curl libnotify google-noto-color-emoji-fonts wtype
# Debian 13+, Ubuntu 25.04+
sudo apt install libgtk-4-dev libgtk4-layer-shell-dev fd-find wl-clipboard curl libnotify-bin fonts-noto-color-emoji wtype
```

You also need Rust 1.93 or newer ([rustup](https://rustup.rs)).

**2. busca**

```sh
cargo install --locked --git https://github.com/castrogusttavo/busca
```

**3. Start it and bind a key**

Hyprland (`hyprland.lua`):

```lua
hl.on("hyprland.start", function() hl.exec_cmd("busca --daemon") end)
hl.bind("SUPER + R", hl.dsp.exec_cmd("busca"))
hl.bind("SUPER + SHIFT + V", hl.dsp.exec_cmd("busca clipboard"))

-- the blur behind the glass
hl.layer_rule({ name = "blur-busca", match = { namespace = "^busca$" }, blur = true, ignore_alpha = 0.2, no_anim = true })
```

Sway (`config`):

```
exec busca --daemon
bindsym $mod+r exec busca
bindsym $mod+Shift+v exec busca clipboard
```

The blur is drawn by the compositor. Without it busca is simply translucent.
Make sure `~/.cargo/bin` is in the `PATH` your compositor sees.

## Keys

| Key | Action |
| --- | --- |
| `Enter` | Open, or copy a result, color or clipboard entry |
| `Ctrl+Enter` | Show in folder |
| `Ctrl+E` | Open in your editor |
| `Ctrl+K` | All actions |
| `Ctrl+C` / `Ctrl+I` | Copy path / details |
| `Ctrl+H` | Clipboard history |
| `Ctrl+D` | Remove from the history |
| `Ctrl+Tab` | Next filter |
| `Tab` | Complete |
| `Esc` | Clear, then close |

## Commands from a key or a bar

```sh
busca emoji        # also: clipboard, case, password, web, json, pomodoro
busca ip
busca pomodoro focus   # short, long, toggle, reset, status
```

Waybar module for the timer; it hides itself when nothing is running:

```jsonc
"custom/pomodoro": {
  "exec": "busca pomodoro status",
  "return-type": "json",
  "interval": 1,
  "on-click": "busca pomodoro toggle",
  "on-click-right": "busca pomodoro reset"
}
```

## Privacy

busca works offline except for two commands you trigger. **My IP** asks
`api.ipify.org`. **Web search** sends what you type in that screen to Google for
suggestions; `suggestions = off` turns that off. The main search never leaves your
machine until you press Enter on the web row.

## Configure

Everything is optional. `~/.config/busca/config`:

```ini
# searched in depth, relative to home (loose files in home are always searched)
folders = Downloads, Documents, Pictures, code
exclude = node_modules, /tools
terminal = kitty
editor = nvim
# auto, light or dark
theme = auto
# en or pt; your locale decides when unset
language = en
# {} is replaced by what you type
search_url = https://duckduckgo.com/?q={}
suggestions = on
# focus, short break, long break (minutes)
pomodoro = 25, 5, 15
```

Without a config, busca searches your user directories, uses `$TERMINAL` (or the
first terminal it finds) and `$EDITOR`.

- **Style:** `~/.config/busca/style.css` is loaded last. The variables are in
  [`themes/dark.css`](themes/dark.css).
- **Icons:** drop an SVG using `currentColor` in `~/.local/share/busca/icons/`
  with the same name as one in [`assets/icons`](assets/icons).

## Contribute

Issues and pull requests are welcome, especially reports from compositors other
than Hyprland.

```sh
cargo test && cargo clippy --all-targets
```

## License

MIT. Icons are from the free set of [Hugeicons](https://hugeicons.com), also
[MIT](assets/icons/LICENSE.md). Emoji names come from
[Emojibase](https://github.com/milesj/emojibase), [MIT](assets/emoji.LICENSE).
