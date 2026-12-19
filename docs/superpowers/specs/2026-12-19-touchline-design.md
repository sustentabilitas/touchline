# Touchline Design Spec

**Date:** 2026-12-19  
**Repository:** `touchline`  
**Targets:**
1. **Herdr TUI Plugin** (`herdr-plugin.toml`, Rust + Ratatui + Tokio)
2. **Herdr App Mod** (`mod/`, native GPUI JS via `gpui-kit` / `gpui-base` / `herdr`)

---

## 1. Overview & Goals

Touchline tracks a chosen football club (e.g., `Arsenal`) across the **Premier League** and **UEFA Champions League**, displaying the club's current table positions alongside a live news feed aggregated from curated and user-configured RSS/Atom feeds.

Both surfaces (Herdr TUI and Herdr App) share the same mental model, zero-config data sources, and unified dashboard layout, while staying idiomatic to each host runtime:
- The **TUI plugin** is a single compiled async Rust binary (`touchline`) declared in `herdr-plugin.toml`.
- The **App mod** is a self-contained JavaScript module in `mod/` rendered natively with GPUI and validated via `herdr-app check`.

---

## 2. Repository Structure

```text
touchline/
├── herdr-plugin.toml        # Herdr TUI plugin manifest
├── Cargo.toml               # Rust workspace/package manifest
├── src/
│   ├── main.rs              # CLI entrypoint (`tui`, `status`, `open`, `quick`)
│   ├── config.rs            # Config loading/saving & Herdr dir resolution
│   ├── state.rs             # Persistent cache & read-article state
│   ├── standings.rs         # Async ESPN PL/UCL client & team matcher
│   ├── news.rs              # Async RSS/Atom aggregator, filter & deduplicator
│   ├── app.rs               # Pure TUI state machine & key/event reducer
│   └── ui.rs                # Ratatui rendering (dashboard, full tables, picker)
├── tests/
│   └── fixtures/            # Recorded ESPN JSON & RSS/Atom XML test fixtures
├── mod/
│   ├── mod.json             # Herdr App mod manifest (overlay + palette)
│   ├── main.js              # Native GPUI View (dashboard, full tables, picker)
│   ├── data.js              # ESPN fetcher, team matcher & localStorage state
│   └── rss.js               # Zero-dependency RSS/Atom parser & feed aggregator
├── scripts/
│   └── install-mod.sh       # Symlinks `mod/` into `~/.config/herdr-app/mods/touchline`
└── docs/
    └── superpowers/
        └── specs/
            └── 2026-12-19-touchline-design.md
```

---

## 3. Herdr TUI Plugin Design

### 3.1 Manifest (`herdr-plugin.toml`)

- `id = "sustentabilitas.touchline"`
- `name = "Touchline"`
- `version = "0.1.0"`
- `min_herdr_version = "0.7.0"`
- `description = "Track your club in the Premier League & Champions League with live team news"`
- `platforms = ["linux", "macos", "windows"]`
- `[[build]]`: `command = ["cargo", "build", "--release"]`
- `[[panes]]`:
  - `dashboard`: `placement = "overlay"`, `title = "Touchline"`, `command = ["target/release/touchline", "tui"]`
  - `quick`: `placement = "popup"`, `width = "80%"`, `height = "75%"`, `title = "Touchline"`, `command = ["target/release/touchline", "tui"]`
- `[[actions]]`:
  - `open`: `title = "Open Touchline dashboard"`, `contexts = ["workspace"]`, `command = ["target/release/touchline", "open"]` (invokes `$HERDR_BIN_PATH plugin pane open --plugin sustentabilitas.touchline --entrypoint dashboard`)
  - `quick`: `title = "Quick-glance Touchline popup"`, `contexts = ["workspace"]`, `command = ["target/release/touchline", "quick"]` (invokes `$HERDR_BIN_PATH plugin pane open --plugin sustentabilitas.touchline --entrypoint quick`)
  - `status`: `title = "Print club standings & unread count"`, `contexts = ["workspace"]`, `command = ["target/release/touchline", "status"]`

### 3.2 Config & State

- **Config path:** `$HERDR_PLUGIN_CONFIG_DIR/config.toml` (standalone fallback: OS config directory `touchline/config.toml`).
  ```toml
  team = "Arsenal"
  refresh_interval_secs = 300
  use_default_feeds = true

  [[feeds]]
  name = "Arseblog"
  url = "https://arseblog.com/feed/"
  filter_by_team = false
  ```
- **State path:** `$HERDR_PLUGIN_STATE_DIR/state.json` (standalone fallback: OS cache/data directory `touchline/state.json`).
  - Stores last-fetched `premier_league: Option<CompetitionTable>`, `champions_league: Option<CompetitionTable>`, `articles: Vec<NewsArticle>`, `last_updated_unix: Option<i64>`, and `read_article_ids: HashSet<String>`.
- **First-run behavior:** If `config.toml` does not exist when `touchline tui` starts, the TUI opens with the Team Picker modal active so the user can choose their club immediately; selecting a team writes `config.toml` and triggers a live refresh.

### 3.3 Data Fetching & Concurrency (`tokio` + `reqwest`)

- **Stale-While-Revalidate:** On launch, `touchline tui` immediately loads `state.json` and renders cached data while spawning concurrent Tokio tasks to refresh PL standings, UCL standings, and each configured RSS/Atom feed. Each completed task sends an event over an unbounded `tokio::sync::mpsc` channel to update the UI live.
- **Standings API (Zero-Config):**
  - Premier League: `https://site.api.espn.com/apis/v2/sports/soccer/eng.1/standings`
  - Champions League: `https://site.api.espn.com/apis/v2/sports/soccer/uefa.champions/standings`
  - Normalized `TeamRow`: `rank`, `name`, `short_name`, `abbreviation`, `played`, `won`, `drawn`, `lost`, `gf`, `ga`, `gd`, `points`.
  - **Team matching:** Case-insensitive match against `name`, `short_name`, and `abbreviation` (exact match first, then substring fallback). If a club does not appear in a competition (e.g., a PL club not in UCL), that competition card renders `"Not in competition"` while full table viewing remains available.
- **News Feeds (`reqwest` + `feed-rs`):**
  - When `use_default_feeds = true`, subscribes to:
    1. BBC Sport Football (`https://feeds.bbci.co.uk/sport/football/rss.xml`, `filter_by_team = true`)
    2. The Guardian Football (`https://www.theguardian.com/football/rss`, `filter_by_team = true`)
    3. Sky Sports Football (`https://www.skysports.com/rss/12040`, `filter_by_team = true`)
    4. Google News Team Search (`https://news.google.com/rss/search?q=<encoded_team>+football+OR+premier+league+OR+champions+league&hl=en-GB&gl=GB&ceid=GB:en`, `filter_by_team = false`)
  - Custom `[[feeds]]` from `config.toml` run concurrently with per-feed request timeouts (10s).
  - Filtering checks article title and summary/description case-insensitively against the configured team name (and matched ESPN `short_name` when available).
  - Articles are deduplicated by canonical URL (falling back to normalized title), assigned a stable ID (hash of canonical URL or title), sorted newest-first, and cross-referenced with `read_article_ids`.

### 3.4 TUI Views & Keybindings

- **Unified Dashboard (default view):**
  - **Header:** `TOUCHLINE · <Team>`, unread count badge, refresh status/timestamp.
  - **Top row (2 side-by-side cards):** Premier League `[1]` and Champions League `[2]`. Each card shows the club's rank/record/GD/points header plus a 3–5 row context window centered on the club (with the club's row highlighted).
  - **Bottom panel:** Scrollable Team News list (`●` unread indicator, title, `[Source]`, relative time) plus a 2-line preview strip showing the selected article's summary snippet and URL.
  - **Footer:** Keybinding legend and non-blocking warning indicator if any feed failed or offline cache is shown.
- **Full Table Views (`1` for PL, `2` for UCL, `Esc`/`0` to return):**
  - Full scrollable standings (20 PL teams / 36 UCL teams), club row highlighted, qualification/relegation zone markers (PL: 1–4 UCL, 5 UEL, 18–20 Relegation; UCL: 1–8 Round of 16, 9–24 Playoffs).
- **Team Picker Modal (`t`):**
  - Live filter input searching across all teams from the fetched PL + UCL tables, or accepting any custom club name on `Enter`. Saves to `config.toml` and refreshes feeds immediately.
- **Keybindings:**
  - `j`/`k` or `↑`/`↓`: move selection (news list on dashboard; table rows in full-table view)
  - `1` / `2`: open full PL / UCL table; `Esc` / `0`: return to dashboard
  - `Enter` / `o`: open selected article in OS default browser (`open` on macOS, `xdg-open` on Linux, `cmd /c start` on Windows) and mark read
  - `m`: toggle read/unread on selected article; `M`: mark all articles read
  - `t`: open Team Picker modal
  - `r`: force refresh standings and feeds
  - `q` / `Ctrl+C`: quit cleanly

---

## 4. Herdr App Mod Design (`mod/`)

### 4.1 Manifest (`mod/mod.json`)

```json
{
  "place": "none",
  "focusable": true,
  "overlay": { "width": 760, "height": 580 },
  "palette": [
    {
      "title": "Touchline: Football Tracker",
      "command": "mod.open",
      "args": { "name": "touchline" },
      "words": "premier league champions league football soccer arsenal news"
    }
  ]
}
```

### 4.2 Self-Contained Data & Persistence (`mod/data.js`, `mod/rss.js`)

- Uses Herdr App's built-in `fetch()` against the exact same ESPN PL/UCL JSON endpoints and curated RSS/Atom feeds.
- `mod/rss.js` implements a lightweight zero-dependency XML parser supporting RSS 2.0 (`<item>`) and Atom (`<entry>`) with CDATA and HTML-entity decoding, team filtering, deduplication, and newest-first sorting.
- Persists configuration (`team`, `customFeeds`, `useDefaultFeeds`), stale-while-revalidate cache (`pl`, `ucl`, `articles`, `lastUpdated`), and `readIds` in `localStorage` under `touchline:*` keys.

### 4.3 Native GPUI Interface (`mod/main.js`)

- Extends `View` from `"gpui-kit"`, using `v_flex`, `h_flex`, `ScrollHandle`, `InputState`, and `Input` from `"gpui-base"`, and `theme()`, `exec()`, `checking()`, `window()`, `closeOverlay()`, `props()` from `"herdr"`.
- Mirrors the TUI's Unified Dashboard:
  - **Header:** Club badge (click to toggle inline team picker), unread counter, Refresh button, Add Feed button, Close button (when shown as overlay).
  - **League Cards:** Side-by-side PL and UCL cards with club rank/points + immediate neighbor rows; clicking either card switches to its full scrollable table view with zone color accents and a Back button.
  - **Team News List:** Scrollable list of articles with unread dot, source badge, relative timestamp, hover highlight, click to open URL in system browser (`exec("open", [url])` on macOS with `xdg-open` fallback) and mark read, plus per-item read/unread toggle and "Mark all read" action.
  - **Inline Team Picker & Feed Input:** Uses `InputState` + `Input` with proper `focus()` / `blur()` / `release()` lifecycle.
- **Lifecycle Hygiene:**
  - `init()` returns early when `checking()` is `true` so `herdr-app check ./mod` validates cleanly without side effects.
  - Refresh timer (`cx.timer.every(300_000, ...)`) skips polling when `window()?.visible === false`.

---

## 5. Error Handling & Verification

- **Network / Offline Resilience:** Both TUI and App Mod render cached standings and news immediately on startup and retain cached data with a subtle warning banner if any or all network requests fail.
- **Partial Feed Failures:** Failing RSS feeds are isolated so healthy feeds and standings still render.
- **Testing & Verification Plan:**
  - Rust unit tests covering ESPN JSON parsing (PL + UCL fixtures), team matching (exact, short name, abbreviation, substring, absent), RSS/Atom parsing, team filtering, deduplication, config/state persistence, and TUI state transitions (`app.rs`).
  - JS unit tests (runnable via `node --test`) covering `mod/rss.js` XML parsing/filtering/dedup and `mod/data.js` ESPN normalization & team matching.
  - End-to-end local checks:
    - `cargo test` & `cargo build --release`
    - `herdr plugin link .`, `herdr plugin action list --plugin sustentabilitas.touchline`, `herdr plugin action invoke sustentabilitas.touchline.status`
    - `herdr-app check ./mod`
