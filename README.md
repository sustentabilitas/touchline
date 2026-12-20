# touchline

![Rust](https://img.shields.io/badge/rust-edition%202021-orange.svg)
![herdr 0.7.0+](https://img.shields.io/badge/herdr-0.7.0%2B-8a2be2)
![Herdr App Mod](https://img.shields.io/badge/herdr--app-mod%20included-22a99a)
![platforms: linux • macOS • Windows](https://img.shields.io/badge/platforms-linux%20%E2%80%A2%20macOS%20%E2%80%A2%20Windows-informational)

**Your football club's Premier League & Champions League standings and live team news — right inside Herdr.** Pick your club once (e.g. Arsenal) and see both league tables alongside curated and custom RSS/Atom feeds with extracted article summaries. Ships as both a **Herdr TUI plugin** (Rust + Ratatui) and a **Herdr App mod** (native GPUI JS).

## Why you'd want it

- **Zero-config standings, two competitions.** Fetches live **Premier League** and **UEFA Champions League** tables directly from ESPN's public endpoints — no API keys, no account setup.
- **Live matchday banner, form & line-ups.** Shows live scores with goal scorers/red cards (auto-polling every 45s during matches), countdown to your club's next PL/UCL fixture, a 5-match `W`/`D`/`L` form strip, and full Starting XI + formation + substitutes (`[3]` in the TUI or `Line-ups` in Herdr App).
- **At-a-glance dashboard + full tables.** See your club's rank, points, W/D/L record, goal difference, and immediate table neighbors side-by-side. Press `1` or `2` (or click a card in Herdr App) to expand the full 20-team PL or 36-team UCL table with qualification and relegation zone colors.
- **Team news with real summaries, not just headlines.** Subscribes automatically to BBC Sport, The Guardian, Sky Sports (filtered to your club), and Google News (with publisher extraction), plus any custom RSS/Atom feeds you add. Extracts clean multi-line article summaries, tracks read/unread state, and opens full articles in your browser.
- **Instant startup, resilient offline.** Uses stale-while-revalidate caching so the dashboard opens immediately with your last snapshot while refreshing standings and feeds concurrently in the background.
- **Switch clubs in two seconds.** Press `t` in the TUI (or click `Club: ...` in Herdr App) to fuzzy-search across all PL & UCL teams or enter any club name.
- **Works in both Herdr TUI and Herdr App.** One repository gives you a compiled Ratatui plugin for terminal Herdr and a zero-dependency native GPUI mod for Herdr App.

## Highlights

These are the main keys in the **Herdr TUI** dashboard:

| Key | Does |
| --- | --- |
| `1`–`9` | Expand the full standings table for any configured league competition |
| `v` | Open **Upcoming Fixtures** (next 3 fixtures per configured league/cup) |
| `3` / `x` | Open **Club Stats Drawer** (top scorers, top assisters & upcoming opponent head-to-head) |
| `l` | Open side-by-side **Line-ups** (Starting XI, formation & substitutes) |
| `Esc` / `0` | Return to the unified dashboard |
| `j` / `k` or `↑` / `↓` | Move through team news (or scroll rows in full-table views) |
| `Space` | Open **In-Pane Reader View** to read a clean excerpt inside Touchline (`o` opens browser) |
| `Enter` / `o` | Open the selected article in your default browser and mark it read |
| `u` / `s` | Toggle **Unread-only** news filter / cycle **Source** filter |
| `f` | Open **In-UI Feed Manager** (toggle default feeds or remove custom feeds) |
| `m` / `M` | Toggle read/unread on the selected article / mark all articles read |
| `t` | Open the inline club picker (fuzzy-search PL & UCL clubs or type any name) |
| `r` | Force refresh standings and all RSS/Atom feeds |
| `q` / `Ctrl+C` | Quit cleanly |

## Quick start

### Herdr TUI Plugin

Requires `cargo` (Rust toolchain) so Herdr can compile the binary on install:

```bash
# 1. Install the plugin straight from GitHub:
herdr plugin install sustentabilitas/touchline

# 2. (Optional) verify it works immediately from the CLI:
herdr plugin action invoke sustentabilitas.touchline.status
```

Then **bind a key** in your Herdr config (`~/.config/herdr/config.toml`) so one keypress summons Touchline:

```toml
[[keys.command]]
key = "prefix+t"
type = "plugin_action"
command = "sustentabilitas.touchline.open"
description = "open Touchline dashboard (overlay)"

[[keys.command]]
key = "prefix+shift+t"
type = "plugin_action"
command = "sustentabilitas.touchline.quick"
description = "open Touchline quick popup"

[[keys.command]]
key = "prefix+alt+t"
type = "plugin_action"
command = "sustentabilitas.touchline.choose-team"
description = "open Touchline club picker"
```

Run `herdr server reload-config`, then press your keybinding. You can also open panes directly at any time:

```bash
herdr plugin pane open --plugin sustentabilitas.touchline --entrypoint dashboard
herdr plugin pane open --plugin sustentabilitas.touchline --entrypoint quick
```

### Herdr App Mod

The Herdr App mod lives in [`mods/touchline/`](mods/touchline/) and has zero build or npm dependencies:

```bash
# 1. Clone and symlink into ~/.config/herdr-app/mods/touchline:
git clone https://github.com/sustentabilitas/touchline.git
cd touchline
./scripts/install-mod.sh

# 2. Validate with herdr-app:
herdr-app check ~/.config/herdr-app/mods/touchline
```

Open the Herdr App command palette and run **Touchline: Football Tracker**. Click `Club: Arsenal` to switch clubs, click either league card for the full scrollable table, or click `+ Feed` to subscribe to any custom RSS/Atom feed.

## Configuration

### Herdr TUI (`config.toml`)

On first launch without a config file, Touchline opens the **Team Picker** automatically and saves your choice to `$(herdr plugin config-dir sustentabilitas.touchline)/config.toml`. You can edit it directly to customize refresh intervals or subscribe to club-specific blogs and podcasts:

```toml
team = "Arsenal"
refresh_interval_secs = 300
use_default_feeds = true

# Competitions to track (ESPN slugs):
# Leagues: eng.1 (PL), uefa.champions (UCL), uefa.europa (UEL), uefa.europa.conf (UECL),
#          eng.w.1 (WSL), esp.1 (La Liga), ita.1 (Serie A), ger.1 (Bundesliga), fra.1 (Ligue 1)
# Cups (live scores, fixtures, form & line-ups): eng.fa (FA Cup), eng.league_cup (Carabao Cup)
competitions = ["eng.1", "uefa.champions", "eng.fa", "eng.league_cup"]

# Optional: highlight up to 2 rival clubs in tables & matchday scoreboard
rivals = ["Liverpool", "Manchester City"]

# Highlight matching news items with ★ and hide muted keywords
highlight_keywords = ["injury", "lineup", "transfer", "confirmed"]
mute_keywords = []

# Optional custom RSS/Atom feeds (filter_by_team defaults to false for club-specific feeds)
[[feeds]]
name = "Arseblog"
url = "https://arseblog.com/feed/"
filter_by_team = false
```

Cached standings, articles, and read-article IDs are stored separately under `$HERDR_PLUGIN_STATE_DIR/state.json`.

### Herdr App Mod

Club selection, custom RSS/Atom feed URLs, cached standings/articles, and read-article IDs are stored in `localStorage` (`touchline:config`, `touchline:cache`, `touchline:readIds`) and editable inline from the mod header (`Club:` and `+ Feed`).

## Publishing to the Herdr Marketplaces

Both Herdr marketplaces auto-index public GitHub repositories by topic — no signup or PR required:

- **Herdr TUI Marketplace ([herdr.dev/plugins](https://herdr.dev/plugins/)):** Indexes public repos with a valid `herdr-plugin.toml` on the default branch and the GitHub topic **`herdr-plugin`** (refreshes every ~30 minutes).
- **Herdr App Gallery ([herdr.dev/gallery/?type=mods](https://herdr.dev/gallery/?type=mods)):** Indexes public repos containing `mods/<name>/` and [`RECIPE.md`](RECIPE.md) with the GitHub topic **`herdr-mod`** (refreshes within ~1 hour).

To publish your fork or push updates to GitHub and enable both listings:

```bash
git push -u origin main
gh repo edit sustentabilitas/touchline \
  --description "Herdr TUI plugin & App mod tracking your club in the Premier League, Champions League, and live team news" \
  --add-topic herdr-plugin \
  --add-topic herdr-mod
```

## Local development

```bash
# Rust TUI plugin: test, lint, build, and link locally
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
herdr plugin link .
herdr plugin action list --plugin sustentabilitas.touchline
herdr plugin action invoke sustentabilitas.touchline.status

# Herdr App mod: run unit tests and validate GPUI view
node --test mods/touchline/data.test.mjs
herdr-app check ./mods/touchline
```

*(If you previously ran `herdr plugin link .` and want to switch to the GitHub-installed copy, run `herdr plugin unlink sustentabilitas.touchline` before `herdr plugin install sustentabilitas/touchline`.)*
