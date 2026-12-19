# Touchline

Track your football club in the **Premier League** & **Champions League** with live **Team News** — available as both a **Herdr TUI Plugin** (Rust + Ratatui) and a native **Herdr App Mod** (GPUI).

## Features

- **Unified Dashboard**: Side-by-side Premier League and Champions League standings context around your club, plus a unified team news feed.
- **Full Standings Views**: Expand either competition to view the full table with qualification and relegation zone coloring.
- **Live Team News**: Aggregates BBC Sport, The Guardian, Sky Sports, and Google News RSS/Atom feeds (filtered to your club), plus custom RSS/Atom feeds.
- **Read Tracking**: Unread indicators, per-article toggle, mark-all-read, and browser launch on click/Enter.
- **Offline Cache**: Persists last fetched standings and articles locally.

---

## 1. Herdr TUI Plugin

### Build & Link

```bash
cargo build --release
herdr plugin link .
```

### Configuration (`config.toml`)

Located at `$HERDR_PLUGIN_CONFIG_DIR/config.toml` (or `~/.config/touchline/config.toml` when run standalone):

```toml
team = "Arsenal"
refresh_interval_secs = 300
use_default_feeds = true

[[feeds]]
name = "Arseblog News"
url = "https://arseblog.news/feed/"
filter_by_team = false
```

### Panes & Actions

Defined in `herdr-plugin.toml`:

- **Panes**
  - `dashboard` (overlay): Full Touchline TUI (`target/release/touchline tui`)
  - `quick` (popup, 80%×75%): Quick-glance Touchline TUI (`target/release/touchline tui`)
- **Actions**
  - `open`: Open Touchline dashboard (`target/release/touchline open`)
  - `quick`: Quick-glance Touchline popup (`target/release/touchline quick`)
  - `status`: Print club standings & unread news count (`target/release/touchline status`)

---

## 2. Herdr App Mod

### Validate

```bash
herdr-app check ./mod
```

### Install

Symlinks `./mod` into `~/.config/herdr-app/mods/touchline`:

```bash
./scripts/install-mod.sh
```

### Usage

Open the Herdr App command palette and search for:

- **`Touchline: Football Tracker`** (`mod.open` with `{ "name": "touchline" }`)

Inside the overlay:
- Click **`Club: <team>`** to switch your tracked club inline.
- Click **`+ Feed`** to add a custom RSS/Atom feed URL.
- Click either standings card to expand the full Premier League or Champions League table.
- Click any news headline to mark it read and open it in your browser, or click its unread dot (`●`/`○`) to toggle read state.

---

## Development & Tests

```bash
cargo test
node --test mod/data.test.mjs
herdr-app check ./mod
```
