# Touchline

Track your football club in the **Premier League** and **UEFA Champions League** alongside live RSS/Atom team news with extracted article summaries — available as both a **Herdr TUI Plugin** (Rust + Ratatui) and a **Herdr App Mod** (native GPUI JS).

---

## Install from GitHub

### Herdr TUI Plugin

Requires `cargo` (Rust toolchain) on your machine so Herdr can compile the plugin during install:

```bash
herdr plugin install sustentabilitas/touchline
```

Then open the dashboard overlay or quick popup:

```bash
herdr plugin pane open --plugin sustentabilitas.touchline --entrypoint dashboard
herdr plugin pane open --plugin sustentabilitas.touchline --entrypoint quick
herdr plugin action invoke sustentabilitas.touchline.status
```

### Herdr App Mod

Clone the repo and symlink `mods/touchline` into your Herdr App mods directory (or ask your Herdr agent to install `sustentabilitas/touchline` from the Herdr Gallery):

```bash
git clone https://github.com/sustentabilitas/touchline.git
cd touchline
./scripts/install-mod.sh
herdr-app check ~/.config/herdr-app/mods/touchline
```

Then open the Herdr App command palette and run **Touchline: Football Tracker**.

---

## Local Development

### Herdr TUI Plugin

```bash
cargo test
cargo build --release
herdr plugin link .
herdr plugin action list --plugin sustentabilitas.touchline
herdr plugin action invoke sustentabilitas.touchline.status
```

**Configuration** (`$(herdr plugin config-dir sustentabilitas.touchline)/config.toml`):

```toml
team = "Arsenal"
refresh_interval_secs = 300
use_default_feeds = true

[[feeds]]
name = "Arseblog"
url = "https://arseblog.com/feed/"
filter_by_team = false
```

**Keybindings:**
- `1` / `2`: Full Premier League / Champions League table (`Esc` / `0` to return)
- `j` / `k` or `↑` / `↓`: Navigate news (or table rows)
- `Enter` / `o`: Open article in browser and mark read
- `m` / `M`: Toggle read / mark all read
- `t`: Switch club
- `r`: Refresh standings & feeds
- `q`: Quit

### Herdr App Mod

```bash
node --test mods/touchline/data.test.mjs
herdr-app check ./mods/touchline
```
