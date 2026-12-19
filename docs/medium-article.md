# Building Touchline: How to Create a Herdr TUI Plugin and a Herdr App Mod (in One Repo)

*A practical deep-dive into Herdr's two extension models, functional Rust pipelines with `tap`, native GPUI mods, and shipping to both Herdr marketplaces.*

---

If you spend your day living inside terminal workspaces and AI coding agents, you've probably come across **[Herdr](https://herdr.dev)** — the terminal workspace manager built for running coding agents across tabs, panes, and remote machines.

What makes Herdr unusually fun to hack on is that **it ships two completely different extension surfaces**:

1. **Herdr TUI Plugins** — language-agnostic executables declared in `herdr-plugin.toml` that open terminal panes, popups, and CLI actions.
2. **Herdr App Mods** — live-reloading JavaScript modules rendered natively on the GPU via **GPUI** (`gpui-kit` / `gpui-base`) with no HTML, no CSS, and no web view.

To explore both surfaces properly, I built **[Touchline](https://github.com/sustentabilitas/touchline)**: a football club tracker that follows your team (say, Arsenal) across the **Premier League** and **UEFA Champions League**, alongside live RSS/Atom team news with extracted article summaries.

Here is how both extension models work, the libraries and patterns that made the implementation clean, and how refactoring the Rust core into single-expression pipelines with the `tap` crate dramatically improved readability.

---

## 1. Herdr TUI Plugins vs. Herdr App Mods

Before writing a line of code, it helps to see how the two extension models differ:

| Dimension | Herdr TUI Plugin (`herdr`) | Herdr App Mod (`herdr-app`) |
| --- | --- | --- |
| **Manifest** | `herdr-plugin.toml` at repo root or subdir | `mods/<name>/mod.json` |
| **Language** | Any executable (Rust, Go, Node, Python, Bash) | JavaScript (ESM) describing native GPUI elements |
| **UI Layer** | Your own TUI (e.g. Ratatui / Bubble Tea) inside a Herdr pane or popup | `gpui-kit` + `gpui-base` (native GPU flex layout, `theme()` colors) |
| **Host API** | The full `herdr` CLI via `$HERDR_BIN_PATH` (or raw socket) | `import { ... } from "herdr"` (`run`, `exec`, `theme`, `openOverlay`, `fetch`) |
| **Config & State** | `$HERDR_PLUGIN_CONFIG_DIR` & `$HERDR_PLUGIN_STATE_DIR` | `localStorage` (scoped per mod) or `fs/promises` under `~/.config/herdr-app` |
| **Verification** | `herdr plugin link .` & `herdr plugin action invoke ...` | `herdr-app check ./mods/<name>` |
| **Marketplace** | Public GitHub repo + topic **`herdr-plugin`** (`herdr.dev/plugins`) | Public GitHub repo + `mods/<name>/` + `RECIPE.md` + topic **`herdr-mod`** (`herdr.dev/gallery/?type=mods`) |

The nicest surprise? **Both can live peacefully in the same repository.** Touchline puts its Rust TUI plugin at the repo root (`herdr-plugin.toml`, `Cargo.toml`, `src/`) and its Herdr App mod under `mods/touchline/`.

---

## 2. How a Herdr TUI Plugin Works

A Herdr TUI plugin has no proprietary SDK. The manifest (`herdr-plugin.toml`) is the entire contract between Herdr and your program:

```toml
id = "sustentabilitas.touchline"
name = "Touchline"
version = "0.1.0"
min_herdr_version = "0.7.0"
platforms = ["linux", "macos", "windows"]

[[build]]
command = ["cargo", "build", "--release"]

[[panes]]
id = "dashboard"
title = "Touchline"
placement = "overlay"
command = ["target/release/touchline", "tui"]

[[panes]]
id = "quick"
title = "Touchline"
placement = "popup"
width = "80%"
height = "75%"
command = ["target/release/touchline", "tui"]

[[actions]]
id = "open"
title = "Open Touchline dashboard"
contexts = ["workspace"]
command = ["target/release/touchline", "open"]
```

When a user runs `herdr plugin install sustentabilitas/touchline`, Herdr clones the repo, shows a trust preview of every command in the manifest, runs `[[build]]`, creates isolated `HERDR_PLUGIN_CONFIG_DIR` and `HERDR_PLUGIN_STATE_DIR` directories, and registers your panes and actions.

When an action runs, Herdr injects `HERDR_BIN_PATH` into the environment. Calling back into Herdr to open a pane is completely portable across macOS, Linux, and Windows:

```rust
let herdr = std::env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".to_string());
Command::new(&herdr)
    .args(["plugin", "pane", "open", "--plugin", PLUGIN_ID, "--entrypoint", entrypoint])
    .status()?;
```

---

## 3. Zero-Config Data & Clean Summary Extraction

Touchline is designed to work out of the box with zero API keys:

- **Standings:** ESPN's public JSON endpoints for Premier League (`eng.1`) and UEFA Champions League (`uefa.champions`) return full tables (20 PL clubs, 36 UCL league-phase clubs) with rank, record, goals for/against, goal difference, and points.
- **News Feeds:** Curated RSS/Atom feeds from BBC Sport, The Guardian, Sky Sports (filtered against your club's name and ESPN `short_name`), Google News (pre-queried for your club), plus any custom `[[feeds]]` you add in `config.toml`.

One practical gotcha with RSS feeds: **raw `<description>` tags are messy.** BBC and Guardian include HTML tags and typographic entities (`&rsquo;`, `&mdash;`), while Google News RSS repeats the headline and publisher inside `<description>` instead of providing a real excerpt.

Touchline cleans this in three steps:
1. Splits Google News `Headline - Publisher` titles so the real publisher (`[The Athletic]`, `[Sky Sports]`) becomes the source badge.
2. Strips HTML tags, decodes entities, and checks both `<summary>` and `<content>` fields.
3. Suppresses summaries that only repeat the headline, and truncates long excerpts at a sentence or word boundary (~280 chars) so the TUI's wrapped `Summary` panel and the App mod's subtitle lines stay crisp.

---

## 4. Refactoring to Functional Rust with the `tap` Crate

Imperative Rust often accumulates boilerplate intermediate variables (`let mut rows = Vec::new(); ... rows.sort_by_key(...); Ok(CompetitionTable { ... })`). Adding the tiny, zero-cost **[`tap`](https://crates.io/crates/tap)** crate gives every Rust type two superpower extension traits:

- **`Pipe::pipe`** — passes a value by value into any function or closure (`x.pipe(f)` instead of `f(x)`), letting data flow strictly left-to-right.
- **`Tap::tap_mut`** — mutates a value in place (like sorting a `Vec`) and returns it straight back into the pipeline.

Look at how `parse_espn_standings` in `src/standings.rs` reads as a **single pipe expression**:

```rust
pub fn parse_espn_standings(competition: Competition, body: &str) -> Result<CompetitionTable> {
    serde_json::from_str::<EspnResponse>(body)
        .with_context(|| format!("failed to parse ESPN {} standings JSON", competition.title()))?
        .pipe(|parsed| {
            let child_entries: Vec<_> = parsed
                .children
                .into_iter()
                .filter_map(|child| child.standings)
                .flat_map(|standings| standings.entries)
                .collect();
            if child_entries.is_empty() {
                parsed.standings.map(|s| s.entries).unwrap_or_default()
            } else {
                child_entries
            }
        })
        .into_iter()
        .enumerate()
        .map(|(idx, entry)| entry_to_team_row(idx, entry))
        .collect::<Vec<_>>()
        .tap_mut(|rows| rows.sort_by_key(|row| row.rank))
        .pipe(|rows| Ok(CompetitionTable { competition, rows }))
}
```

And look at `merge_and_sort_articles` in `src/news.rs` — flatten all concurrent feed batches, sort newest-first in place with `.tap_mut(...)`, and pipe straight into `dedupe_articles`:

```rust
pub fn merge_and_sort_articles(batches: Vec<Vec<NewsArticle>>) -> Vec<NewsArticle> {
    batches
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .tap_mut(|items| {
            items.sort_by(|a, b| {
                b.published_unix
                    .cmp(&a.published_unix)
                    .then_with(|| a.title.cmp(&b.title))
            });
        })
        .pipe(dedupe_articles)
}
```

Even file persistence (`src/config.rs` and `src/state.rs`) becomes a single readable chain:

```rust
pub fn load_config(path: &Path) -> Result<(Config, bool)> {
    if !path.exists() {
        return Ok((Config::default(), false));
    }

    fs::read_to_string(path)
        .with_context(|| format!("failed to read config file at {}", path.display()))?
        .pipe(|raw| toml::from_str::<Config>(&raw))
        .with_context(|| format!("failed to parse config TOML at {}", path.display()))
        .map(|config| (config, true))
}
```

No `let mut`, no awkward inside-out nested calls, and zero runtime overhead — the compiler inlines `.pipe` and `.tap_mut` completely away.

---

## 5. Three TUI Techniques Worth Stealing

### A. Generation-Tagged Async Refreshes
Touchline fetches PL standings, UCL standings, and 4+ RSS feeds concurrently on Tokio tasks. What happens if you switch from **Arsenal** to **Liverpool** while Arsenal's RSS feeds are still in flight?

Tag every background refresh with a monotonically increasing `generation: u64`. When a `BgEvent` arrives on the `mpsc` channel, if `event.generation != current_generation`, drop it immediately. Stale responses can never overwrite a newly selected club.

### B. Stale-While-Revalidate Startup
Opening a TUI plugin and staring at a blank spinner feels sluggish. On launch, Touchline synchronously loads `state.json` (last standings, articles, and read IDs) so the first frame renders real data in milliseconds, while Tokio refreshes everything in the background and updates the UI as each task completes.

### C. Testing Ratatui Layouts Without a Terminal
By keeping state transitions pure in `src/app.rs` and rendering in `src/ui.rs`, we can test every view (Dashboard, Full PL Table, Full UCL Table, Team Picker modal, and tiny terminal sizes) inside `cargo test` using Ratatui's `TestBackend`:

```rust
let backend = TestBackend::new(100, 32);
let mut terminal = Terminal::new(backend).unwrap();
terminal.draw(|frame| draw(frame, &app)).unwrap();
```

---

## 6. How a Herdr App Mod Works (`gpui-kit`)

Herdr App mods are a completely different beast — and surprisingly lightweight. There is no bundler, no `node_modules`, and no browser DOM. You write plain ESM JavaScript that describes GPUI elements, and Rust draws them directly on the GPU.

`mods/touchline/mod.json` registers Touchline as an on-demand command palette overlay (`780×600`) without cluttering the user's layout:

```json
{
  "place": "none",
  "focusable": true,
  "overlay": { "width": 780, "height": 600 },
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

Inside `mods/touchline/main.js`, your default export extends `View` from `"gpui-kit"`, uses `theme()` so it inherits the user's dark/light theme automatically, and follows **two critical lifecycle rules**:

```js
init(_props, cx) {
  this.config = loadConfig();
  this.cache = loadCache();
  this.readIds = loadReadIds();
  this.scroll = ScrollHandle.new();
  this.handle = cx.focus_handle();

  // Rule 1: Skip side effects during `herdr-app check`
  if (checking()) return;

  this.refresh(cx);
  cx.timer.every(300_000, (cx) => {
    // Rule 2: Don't poll while the Herdr window is hidden
    if (appWindow()?.visible === false) return;
    this.refresh(cx);
  });
}
```

Because `mods/touchline/rss.js` and `mods/touchline/data.js` are pure ESM with zero external dependencies, we can test the exact same parsing, filtering, and standings normalization logic with Node's built-in test runner (`node --test mods/touchline/data.test.mjs`) and validate the GPUI view with `herdr-app check ./mods/touchline`.

---

## 7. Publishing to Both Herdr Marketplaces

Both Herdr registries are decentralized and GitHub-native — no accounts, no submission forms:

1. **Herdr TUI Marketplace (`herdr.dev/plugins`):** Push `herdr-plugin.toml` to your public repo's default branch and add the topic **`herdr-plugin`**. Anyone can then run:
   ```bash
   herdr plugin install sustentabilitas/touchline
   ```
2. **Herdr App Gallery (`herdr.dev/gallery/?type=mods`):** Place your mod in `mods/<name>/`, include a `RECIPE.md` describing what it builds, and add the topic **`herdr-mod`**.

---

## Libraries & Tools Worth Keeping in Your Toolbox

- **`tap`** (`Pipe`, `Tap`) — Turns multi-step Rust transformations into clean, zero-cost single-pipe expressions.
- **`ratatui` + `crossterm` (`event-stream`)** — Pair Crossterm's async `EventStream` with `tokio::select!` so keyboard input, refresh timers, and background HTTP tasks coexist cleanly on one event loop.
- **`feed-rs`** — Handles RSS 1.0/2.0, Atom, and JSON Feed under one unified Rust model.
- **`reqwest` (`rustls-tls`)** — Portable TLS across macOS, Linux, and Windows without OpenSSL headaches during `herdr plugin install`.
- **`herdr-app check` + `node --test`** — Fast, zero-dependency verification loop for Herdr App GPUI mods.

---

*You can browse the full source code for both the Herdr TUI plugin and Herdr App mod at [github.com/sustentabilitas/touchline](https://github.com/sustentabilitas/touchline).*
