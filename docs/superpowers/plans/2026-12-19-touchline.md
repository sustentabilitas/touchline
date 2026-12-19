# Touchline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build Touchline — both a Herdr TUI plugin (Rust + Ratatui + Tokio) and a Herdr App mod (native GPUI JS) — that tracks a user's club in the Premier League and UEFA Champions League tables alongside live RSS/Atom team news.

**Architecture:** The Herdr TUI plugin is a single compiled async Rust binary (`touchline`) declared in `herdr-plugin.toml`, using stale-while-revalidate caching in `$HERDR_PLUGIN_STATE_DIR/state.json` and concurrent Tokio tasks over `reqwest` for ESPN standings and `feed-rs` for RSS/Atom feeds. The Herdr App mod in `mod/` is a self-contained native GPUI JavaScript module using built-in `fetch()`, `localStorage`, and `theme()` colors, validated via `herdr-app check ./mod`.

**Tech Stack:** Rust (`tokio`, `reqwest`, `serde`, `serde_json`, `toml`, `feed-rs`, `chrono`, `ratatui`, `crossterm`, `clap`, `dirs`), JavaScript (`gpui-kit`, `gpui-base`, `herdr`), `herdr` CLI, `herdr-app` CLI.

---

## File Structure

- `Cargo.toml`, `.gitignore`, `herdr-plugin.toml` — Rust package manifest, git ignores, Herdr TUI plugin manifest
- `src/lib.rs` — Library exports for unit/integration tests
- `src/config.rs` — Config schema (`config.toml`), default feeds, Herdr/standalone directory resolution
- `src/state.rs` — Persistent stale-while-revalidate cache & read-article tracking (`state.json`)
- `src/standings.rs` — ESPN PL/UCL JSON client, normalized `CompetitionTable`/`TeamRow`, fuzzy/exact team matcher
- `src/news.rs` — Async RSS/Atom feed fetcher (`feed-rs`), team filter, URL/title deduplicator, newest-first sorter
- `src/app.rs` — Pure TUI state machine (views, navigation, team picker, read toggles, refresh/warning status)
- `src/ui.rs` — Ratatui renderer (unified dashboard, full PL/UCL tables with zone colors, team picker modal)
- `src/main.rs` — CLI entrypoint (`tui`, `status`, `open`, `quick`), Tokio event loop, OS browser launcher
- `mod/rss.js` — Zero-dependency RSS 2.0 & Atom XML parser, team filter, deduplicator
- `mod/data.js` — ESPN PL/UCL fetcher, team matcher, `localStorage` config/cache/read-state helpers
- `mod/data.test.mjs` — Node test suite (`node --test`) for `mod/rss.js` and `mod/data.js`
- `mod/mod.json`, `mod/main.js` — Herdr App mod manifest (overlay + palette) and native GPUI View
- `scripts/install-mod.sh`, `README.md` — Mod symlink installer and usage/install docs

---

### Task 1: Project Scaffold & Herdr TUI Manifest

**Files:**
- Create: `.gitignore`
- Create: `Cargo.toml`
- Create: `herdr-plugin.toml`
- Create: `src/lib.rs`
- Create: `src/main.rs`

- [ ] **Step 1: Create `.gitignore`**

```gitignore
/target
Cargo.lock
.DS_Store
```

- [ ] **Step 2: Create `Cargo.toml`**

```toml
[package]
name = "touchline"
version = "0.1.0"
edition = "2021"
description = "Herdr TUI plugin tracking your football club in the Premier League, Champions League, and live team news"

[dependencies]
anyhow = "1.0"
chrono = { version = "0.4", features = ["serde"] }
clap = { version = "4.5", features = ["derive"] }
crossterm = { version = "0.28", features = ["event-stream"] }
dirs = "6.0"
feed-rs = "2.3"
futures = "0.3"
ratatui = "0.29"
reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "json", "gzip"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
tokio = { version = "1.43", features = ["full"] }
toml = "0.8"

[dev-dependencies]
tempfile = "3.15"
```

- [ ] **Step 3: Create `herdr-plugin.toml`**

```toml
id = "sustentabilitas.touchline"
name = "Touchline"
version = "0.1.0"
min_herdr_version = "0.7.0"
description = "Track your club in the Premier League & Champions League with live team news"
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

[[actions]]
id = "quick"
title = "Quick-glance Touchline popup"
contexts = ["workspace"]
command = ["target/release/touchline", "quick"]

[[actions]]
id = "status"
title = "Print club standings & unread news count"
contexts = ["workspace"]
command = ["target/release/touchline", "status"]
```

- [ ] **Step 4: Create stub `src/lib.rs` and `src/main.rs`**

`src/lib.rs`:
```rust
pub const PLUGIN_ID: &str = "sustentabilitas.touchline";
```

`src/main.rs`:
```rust
fn main() {
    println!("touchline {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 5: Verify build compiles**

Run: `cargo check`
Expected: Compiles cleanly with exit code 0.

- [ ] **Step 6: Commit**

```bash
git add .gitignore Cargo.toml herdr-plugin.toml src/lib.rs src/main.rs
git commit -m "chore: scaffold Rust package and Herdr TUI plugin manifest"
```

---

### Task 2: Config & Persistent State Modules

**Files:**
- Create: `src/config.rs`
- Create: `src/state.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Write `src/config.rs` with unit tests**

```rust
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FeedConfig {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub filter_by_team: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    #[serde(default = "default_team")]
    pub team: String,
    #[serde(default = "default_refresh_interval_secs")]
    pub refresh_interval_secs: u64,
    #[serde(default = "default_use_default_feeds")]
    pub use_default_feeds: bool,
    #[serde(default)]
    pub feeds: Vec<FeedConfig>,
}

fn default_team() -> String {
    "Arsenal".to_string()
}

fn default_refresh_interval_secs() -> u64 {
    300
}

fn default_use_default_feeds() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            team: default_team(),
            refresh_interval_secs: default_refresh_interval_secs(),
            use_default_feeds: default_use_default_feeds(),
            feeds: Vec::new(),
        }
    }
}

pub struct AppPaths {
    pub config_dir: PathBuf,
    pub state_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let config_dir = std::env::var_os("HERDR_PLUGIN_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::config_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("touchline")
            });

        let state_dir = std::env::var_os("HERDR_PLUGIN_STATE_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::cache_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("touchline")
            });

        Self {
            config_dir,
            state_dir,
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn state_file(&self) -> PathBuf {
        self.state_dir.join("state.json")
    }
}

/// Returns `(config, existed_on_disk)`.
pub fn load_config(path: &Path) -> Result<(Config, bool)> {
    if !path.exists() {
        return Ok((Config::default(), false));
    }
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed reading config at {}", path.display()))?;
    let cfg: Config = toml::from_str(&raw)
        .with_context(|| format!("failed parsing TOML config at {}", path.display()))?;
    Ok((cfg, true))
}

pub fn save_config(path: &Path, config: &Config) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed creating config dir {}", parent.display()))?;
    }
    let serialized = toml::to_string_pretty(config).context("failed serializing config")?;
    fs::write(path, serialized)
        .with_context(|| format!("failed writing config at {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_config_returns_default_and_false() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (cfg, existed) = load_config(&path).unwrap();
        assert!(!existed);
        assert_eq!(cfg.team, "Arsenal");
        assert_eq!(cfg.refresh_interval_secs, 300);
        assert!(cfg.use_default_feeds);
        assert!(cfg.feeds.is_empty());
    }

    #[test]
    fn round_trip_config_with_custom_feeds() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("config.toml");
        let cfg = Config {
            team: "Liverpool".to_string(),
            refresh_interval_secs: 120,
            use_default_feeds: true,
            feeds: vec![FeedConfig {
                name: "This Is Anfield".to_string(),
                url: "https://www.thisisanfield.com/feed/".to_string(),
                filter_by_team: false,
            }],
        };
        save_config(&path, &cfg).unwrap();
        let (loaded, existed) = load_config(&path).unwrap();
        assert!(existed);
        assert_eq!(loaded, cfg);
    }
}
```

- [ ] **Step 2: Write `src/state.rs` with unit tests**

```rust
use crate::news::NewsArticle;
use crate::standings::CompetitionTable;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppStateCache {
    pub premier_league: Option<CompetitionTable>,
    pub champions_league: Option<CompetitionTable>,
    #[serde(default)]
    pub articles: Vec<NewsArticle>,
    pub last_updated_unix: Option<i64>,
    #[serde(default)]
    pub read_article_ids: HashSet<String>,
}

pub fn load_state(path: &Path) -> AppStateCache {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppStateCache::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_state(path: &Path, state: &AppStateCache) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed creating state dir {}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(state).context("failed serializing state")?;
    fs::write(path, json).with_context(|| format!("failed writing state at {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_or_corrupt_state_returns_default() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("state.json");
        assert!(load_state(&missing).articles.is_empty());

        fs::write(&missing, "{not valid json").unwrap();
        assert!(load_state(&missing).articles.is_empty());
    }

    #[test]
    fn round_trip_state_preserves_read_ids() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("state.json");
        let mut cache = AppStateCache::default();
        cache.read_article_ids.insert("art-1".to_string());
        cache.last_updated_unix = Some(1_700_000_000);
        save_state(&path, &cache).unwrap();

        let loaded = load_state(&path);
        assert!(loaded.read_article_ids.contains("art-1"));
        assert_eq!(loaded.last_updated_unix, Some(1_700_000_000));
    }
}
```

Note: `state.rs` references `crate::standings::CompetitionTable` and `crate::news::NewsArticle`. We will expose `config` in `src/lib.rs` right now and add `standings`, `news`, and `state` in Tasks 3–4 (or declare minimal stub structs in Tasks 3–4). Let's keep `config` tested now and wire `state` right after Tasks 3–4!

- [ ] **Step 3: Export `config` in `src/lib.rs` and run config tests**

```rust
pub mod config;

pub const PLUGIN_ID: &str = "sustentabilitas.touchline";
```

Run: `cargo test config::tests`
Expected: `2 passed; 0 failed`

- [ ] **Step 4: Commit**

```bash
git add src/config.rs src/state.rs src/lib.rs
git commit -m "feat: add config and persistent state cache modules"
```

---

### Task 3: ESPN Standings Client & Team Matching

**Files:**
- Create: `src/standings.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Implement `src/standings.rs` with ESPN parsing, team matching, context window slicing, and unit tests**

```rust
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PREMIER_LEAGUE_URL: &str =
    "https://site.api.espn.com/apis/v2/sports/soccer/eng.1/standings";
pub const CHAMPIONS_LEAGUE_URL: &str =
    "https://site.api.espn.com/apis/v2/sports/soccer/uefa.champions/standings";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Competition {
    PremierLeague,
    ChampionsLeague,
}

impl Competition {
    pub fn title(&self) -> &'static str {
        match self {
            Self::PremierLeague => "Premier League",
            Self::ChampionsLeague => "Champions League",
        }
    }

    pub fn url(&self) -> &'static str {
        match self {
            Self::PremierLeague => PREMIER_LEAGUE_URL,
            Self::ChampionsLeague => CHAMPIONS_LEAGUE_URL,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamRow {
    pub rank: u32,
    pub name: String,
    pub short_name: String,
    pub abbreviation: String,
    pub played: u32,
    pub won: u32,
    pub drawn: u32,
    pub lost: u32,
    pub gf: u32,
    pub ga: u32,
    pub gd: i32,
    pub points: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompetitionTable {
    pub competition: Competition,
    pub rows: Vec<TeamRow>,
}

impl CompetitionTable {
    /// Finds the index of the best matching team row (exact name/short/abbr first, then substring).
    pub fn find_team_index(&self, query: &str) -> Option<usize> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return None;
        }
        // Pass 1: exact match
        if let Some(idx) = self.rows.iter().position(|r| {
            r.name.to_lowercase() == q
                || r.short_name.to_lowercase() == q
                || r.abbreviation.to_lowercase() == q
        }) {
            return Some(idx);
        }
        // Pass 2: substring match
        self.rows.iter().position(|r| {
            r.name.to_lowercase().contains(&q)
                || r.short_name.to_lowercase().contains(&q)
                || q.contains(&r.short_name.to_lowercase())
        })
    }

    pub fn find_team(&self, query: &str) -> Option<&TeamRow> {
        self.find_team_index(query).map(|i| &self.rows[i])
    }

    /// Returns a slice of up to `window` rows centered around the matched team (or top `window` if absent).
    pub fn context_rows(&self, query: &str, window: usize) -> Vec<(&TeamRow, bool)> {
        if self.rows.is_empty() || window == 0 {
            return Vec::new();
        }
        let matched = self.find_team_index(query);
        let len = self.rows.len();
        let take = window.min(len);
        let start = match matched {
            Some(idx) => {
                let half = take / 2;
                let max_start = len.saturating_sub(take);
                idx.saturating_sub(half).min(max_start)
            }
            None => 0,
        };
        (start..start + take)
            .map(|i| (&self.rows[i], matched == Some(i)))
            .collect()
    }
}

pub fn parse_espn_standings(competition: Competition, body: &str) -> Result<CompetitionTable> {
    let root: Value =
        serde_json::from_str(body).context("invalid JSON from ESPN standings endpoint")?;
    let mut rows = Vec::new();

    if let Some(children) = root.get("children").and_then(|v| v.as_array()) {
        for child in children {
            let Some(entries) = child
                .get("standings")
                .and_then(|s| s.get("entries"))
                .and_then(|e| e.as_array())
            else {
                continue;
            };
            for (idx, entry) in entries.iter().enumerate() {
                let Some(team) = entry.get("team") else {
                    continue;
                };
                let name = team
                    .get("displayName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown")
                    .to_string();
                let short_name = team
                    .get("shortDisplayName")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&name)
                    .to_string();
                let abbreviation = team
                    .get("abbreviation")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let stats = entry.get("stats").and_then(|v| v.as_array());
                let stat_i64 = |key: &str| -> i64 {
                    stats
                        .and_then(|arr| {
                            arr.iter().find(|s| {
                                s.get("name").and_then(|n| n.as_str()) == Some(key)
                            })
                        })
                        .and_then(|s| {
                            s.get("value")
                                .and_then(|v| v.as_f64())
                                .map(|f| f.round() as i64)
                                .or_else(|| {
                                    s.get("displayValue")
                                        .and_then(|v| v.as_str())
                                        .and_then(|d| d.trim().parse::<i64>().ok())
                                })
                        })
                        .unwrap_or(0)
                };

                let rank = stat_i64("rank").max(0) as u32;
                rows.push(TeamRow {
                    rank: if rank > 0 { rank } else { (idx + 1) as u32 },
                    name,
                    short_name,
                    abbreviation,
                    played: stat_i64("gamesPlayed").max(0) as u32,
                    won: stat_i64("wins").max(0) as u32,
                    drawn: stat_i64("ties").max(0) as u32,
                    lost: stat_i64("losses").max(0) as u32,
                    gf: stat_i64("pointsFor").max(0) as u32,
                    ga: stat_i64("pointsAgainst").max(0) as u32,
                    gd: stat_i64("pointDifferential") as i32,
                    points: stat_i64("points").max(0) as u32,
                });
            }
        }
    }

    rows.sort_by_key(|r| r.rank);
    Ok(CompetitionTable { competition, rows })
}

pub async fn fetch_standings(
    client: &reqwest::Client,
    competition: Competition,
) -> Result<CompetitionTable> {
    let resp = client
        .get(competition.url())
        .send()
        .await
        .with_context(|| format!("failed fetching {} standings", competition.title()))?
        .error_for_status()
        .with_context(|| format!("HTTP error fetching {} standings", competition.title()))?;
    let body = resp.text().await.context("failed reading standings body")?;
    parse_espn_standings(competition, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ESPN: &str = r#"{
      "children": [{
        "standings": {
          "entries": [
            {
              "team": { "displayName": "Arsenal", "shortDisplayName": "Arsenal", "abbreviation": "ARS" },
              "stats": [
                { "name": "rank", "value": 1.0 },
                { "name": "gamesPlayed", "value": 15.0 },
                { "name": "wins", "value": 10.0 },
                { "name": "ties", "value": 4.0 },
                { "name": "losses", "value": 1.0 },
                { "name": "pointsFor", "value": 25.0 },
                { "name": "pointsAgainst", "value": 12.0 },
                { "name": "pointDifferential", "value": 13.0 },
                { "name": "points", "value": 34.0 }
              ]
            },
            {
              "team": { "displayName": "Manchester City", "shortDisplayName": "Man City", "abbreviation": "MCI" },
              "stats": [
                { "name": "rank", "value": 2.0 },
                { "name": "gamesPlayed", "value": 15.0 },
                { "name": "wins", "value": 9.0 },
                { "name": "ties", "value": 3.0 },
                { "name": "losses", "value": 3.0 },
                { "name": "pointsFor", "value": 30.0 },
                { "name": "pointsAgainst", "value": 16.0 },
                { "name": "pointDifferential", "value": 14.0 },
                { "name": "points", "value": 30.0 }
              ]
            },
            {
              "team": { "displayName": "Liverpool", "shortDisplayName": "Liverpool", "abbreviation": "LIV" },
              "stats": [
                { "name": "rank", "value": 3.0 },
                { "name": "gamesPlayed", "value": 15.0 },
                { "name": "wins", "value": 8.0 },
                { "name": "ties", "value": 5.0 },
                { "name": "losses", "value": 2.0 },
                { "name": "pointsFor", "value": 24.0 },
                { "name": "pointsAgainst", "value": 14.0 },
                { "name": "pointDifferential", "value": 10.0 },
                { "name": "points", "value": 29.0 }
              ]
            }
          ]
        }
      }]
    }"#;

    #[test]
    fn parses_espn_standings_and_matches_team_variants() {
        let table = parse_espn_standings(Competition::PremierLeague, SAMPLE_ESPN).unwrap();
        assert_eq!(table.rows.len(), 3);
        let ars = table.find_team("arsenal").unwrap();
        assert_eq!(ars.rank, 1);
        assert_eq!(ars.points, 34);
        assert_eq!(ars.gd, 13);

        assert_eq!(table.find_team("Man City").unwrap().abbreviation, "MCI");
        assert_eq!(table.find_team("LIV").unwrap().rank, 3);
        assert!(table.find_team("Barcelona").is_none());
    }

    #[test]
    fn context_rows_highlights_matched_team() {
        let table = parse_espn_standings(Competition::PremierLeague, SAMPLE_ESPN).unwrap();
        let ctx = table.context_rows("Man City", 3);
        assert_eq!(ctx.len(), 3);
        assert!(!ctx[0].1);
        assert!(ctx[1].1);
        assert_eq!(ctx[1].0.abbreviation, "MCI");
    }
}
```

- [ ] **Step 2: Export `standings` in `src/lib.rs` and run tests**

```rust
pub mod config;
pub mod standings;

pub const PLUGIN_ID: &str = "sustentabilitas.touchline";
```

Run: `cargo test standings::tests`
Expected: `2 passed; 0 failed`

- [ ] **Step 3: Commit**

```bash
git add src/standings.rs src/lib.rs
git commit -m "feat: add ESPN Premier League and Champions League standings client"
```

---

### Task 4: Async RSS/Atom News Aggregator

**Files:**
- Create: `src/news.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Implement `src/news.rs` with default feeds, RSS/Atom parsing, team filtering, deduplication, and unit tests**

```rust
use crate::config::{Config, FeedConfig};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewsArticle {
    pub id: String,
    pub title: String,
    pub url: String,
    pub source: String,
    pub summary: String,
    pub published_unix: Option<i64>,
}

pub fn default_feeds_for_team(team: &str) -> Vec<FeedConfig> {
    let encoded = url_encode(team);
    vec![
        FeedConfig {
            name: "BBC Sport".to_string(),
            url: "https://feeds.bbci.co.uk/sport/football/rss.xml".to_string(),
            filter_by_team: true,
        },
        FeedConfig {
            name: "Guardian".to_string(),
            url: "https://www.theguardian.com/football/rss".to_string(),
            filter_by_team: true,
        },
        FeedConfig {
            name: "Sky Sports".to_string(),
            url: "https://www.skysports.com/rss/12040".to_string(),
            filter_by_team: true,
        },
        FeedConfig {
            name: "Google News".to_string(),
            url: format!(
                "https://news.google.com/rss/search?q={encoded}+football+OR+%22premier+league%22+OR+%22champions+league%22&hl=en-GB&gl=GB&ceid=GB:en"
            ),
            filter_by_team: false,
        },
    ]
}

pub fn effective_feeds(config: &Config) -> Vec<FeedConfig> {
    let mut all = Vec::new();
    if config.use_default_feeds {
        all.extend(default_feeds_for_team(&config.team));
    }
    all.extend(config.feeds.iter().cloned());
    all
}

fn url_encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn stable_article_id(url: &str, title: &str) -> String {
    let key = if !url.trim().is_empty() {
        normalize_url(url)
    } else {
        title.trim().to_lowercase()
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn normalize_url(url: &str) -> String {
    url.trim()
        .split('#')
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_lowercase()
}

pub fn matches_team_terms(title: &str, summary: &str, terms: &[String]) -> bool {
    let haystack = format!("{} {}", title.to_lowercase(), summary.to_lowercase());
    terms
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .any(|t| haystack.contains(&t))
}

pub fn parse_feed_bytes(
    source_name: &str,
    bytes: &[u8],
    filter_by_team: bool,
    team_terms: &[String],
) -> Result<Vec<NewsArticle>> {
    let feed = feed_rs::parser::parse(bytes)
        .with_context(|| format!("failed parsing feed for {source_name}"))?;
    let mut articles = Vec::new();
    for entry in feed.entries {
        let title = entry
            .title
            .map(|t| strip_html(&t.content))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let url = entry
            .links
            .first()
            .map(|l| l.href.clone())
            .unwrap_or_default();
        let summary = entry
            .summary
            .map(|s| strip_html(&s.content))
            .unwrap_or_default();
        if filter_by_team && !matches_team_terms(&title, &summary, team_terms) {
            continue;
        }
        let published_unix = entry
            .published
            .or(entry.updated)
            .map(|dt: DateTime<Utc>| dt.timestamp());
        let id = stable_article_id(&url, &title);
        articles.push(NewsArticle {
            id,
            title,
            url,
            source: source_name.to_string(),
            summary,
            published_unix,
        });
    }
    Ok(articles)
}

pub fn merge_and_sort_articles(batches: Vec<Vec<NewsArticle>>) -> Vec<NewsArticle> {
    let mut seen_ids = HashSet::new();
    let mut seen_titles = HashSet::new();
    let mut merged = Vec::new();
    for batch in batches {
        for article in batch {
            let norm_title = article.title.trim().to_lowercase();
            if seen_ids.insert(article.id.clone()) && seen_titles.insert(norm_title) {
                merged.push(article);
            }
        }
    }
    merged.sort_by(|a, b| {
        b.published_unix
            .unwrap_or(0)
            .cmp(&a.published_unix.unwrap_or(0))
            .then_with(|| a.title.cmp(&b.title))
    });
    merged
}

pub async fn fetch_feed(
    client: &reqwest::Client,
    feed: &FeedConfig,
    team_terms: &[String],
) -> Result<Vec<NewsArticle>> {
    let resp = client
        .get(&feed.url)
        .send()
        .await
        .with_context(|| format!("failed fetching feed {}", feed.name))?
        .error_for_status()
        .with_context(|| format!("HTTP error fetching feed {}", feed.name))?;
    let bytes = resp.bytes().await.context("failed reading feed bytes")?;
    parse_feed_bytes(&feed.name, &bytes, feed.filter_by_team, team_terms)
}

pub fn relative_age(published_unix: Option<i64>, now_unix: i64) -> String {
    let Some(ts) = published_unix else {
        return String::new();
    };
    let diff = (now_unix - ts).max(0);
    if diff < 60 {
        format!("{diff}s ago")
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
    <rss version="2.0"><channel><title>BBC Football</title>
      <item>
        <title>Arsenal extend lead at top of Premier League</title>
        <link>https://bbc.co.uk/sport/football/1</link>
        <description>&lt;p&gt;Mikel Arteta praises squad.&lt;/p&gt;</description>
        <pubDate>Fri, 19 Dec 2026 10:00:00 GMT</pubDate>
      </item>
      <item>
        <title>Chelsea sign new defender</title>
        <link>https://bbc.co.uk/sport/football/2</link>
        <description>Blues strengthen backline.</description>
        <pubDate>Fri, 19 Dec 2026 11:00:00 GMT</pubDate>
      </item>
    </channel></rss>"#;

    const SAMPLE_ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
    <feed xmlns="http://www.w3.org/2005/Atom">
      <title>Club Blog</title>
      <entry>
        <title>Arsenal tactical breakdown</title>
        <link href="https://blog.example.com/arsenal-tactics"/>
        <updated>2026-12-19T12:00:00Z</updated>
        <summary>Midfield control was decisive.</summary>
      </entry>
    </feed>"#;

    #[test]
    fn parses_rss_and_filters_by_team() {
        let terms = vec!["Arsenal".to_string()];
        let items = parse_feed_bytes("BBC Sport", SAMPLE_RSS.as_bytes(), true, &terms).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Arsenal extend lead at top of Premier League");
        assert_eq!(items[0].summary, "Mikel Arteta praises squad.");
    }

    #[test]
    fn merges_rss_and_atom_deduplicates_and_sorts_newest_first() {
        let terms = vec!["Arsenal".to_string()];
        let b1 = parse_feed_bytes("BBC Sport", SAMPLE_RSS.as_bytes(), true, &terms).unwrap();
        let b2 = parse_feed_bytes("Club Blog", SAMPLE_ATOM.as_bytes(), false, &terms).unwrap();
        let merged = merge_and_sort_articles(vec![b1.clone(), b2, b1]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].source, "Club Blog");
        assert_eq!(merged[1].source, "BBC Sport");
    }
}
```

- [ ] **Step 2: Export `news` and `state` in `src/lib.rs` and run all tests**

```rust
pub mod config;
pub mod news;
pub mod standings;
pub mod state;

pub const PLUGIN_ID: &str = "sustentabilitas.touchline";
```

Run: `cargo test`
Expected: `6 passed; 0 failed`

- [ ] **Step 3: Commit**

```bash
git add src/news.rs src/lib.rs
git commit -m "feat: add async RSS/Atom news aggregator with team filtering and dedup"
```

---

### Task 5: TUI State Machine & Key Reducer

**Files:**
- Create: `src/app.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Implement `src/app.rs` with pure state transitions and unit tests**

```rust
use crate::config::Config;
use crate::news::NewsArticle;
use crate::standings::{Competition, CompetitionTable};
use crate::state::AppStateCache;
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Dashboard,
    FullTable(Competition),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppAction {
    None,
    Quit,
    Refresh,
    OpenUrl(String),
    SaveConfig,
    SaveState,
}

pub struct App {
    pub config: Config,
    pub premier_league: Option<CompetitionTable>,
    pub champions_league: Option<CompetitionTable>,
    pub articles: Vec<NewsArticle>,
    pub read_ids: HashSet<String>,
    pub last_updated_unix: Option<i64>,

    pub view: ViewMode,
    pub news_selected: usize,
    pub table_selected: usize,
    pub refreshing: bool,
    pub warnings: Vec<String>,

    pub team_picker_open: bool,
    pub team_query: String,
    pub team_picker_selected: usize,
}

impl App {
    pub fn new(config: Config, cache: AppStateCache, open_picker_on_start: bool) -> Self {
        Self {
            config,
            premier_league: cache.premier_league,
            champions_league: cache.champions_league,
            articles: cache.articles,
            read_ids: cache.read_article_ids,
            last_updated_unix: cache.last_updated_unix,
            view: ViewMode::Dashboard,
            news_selected: 0,
            table_selected: 0,
            refreshing: false,
            warnings: Vec::new(),
            team_picker_open: open_picker_on_start,
            team_query: String::new(),
            team_picker_selected: 0,
        }
    }

    pub fn to_state_cache(&self) -> AppStateCache {
        AppStateCache {
            premier_league: self.premier_league.clone(),
            champions_league: self.champions_league.clone(),
            articles: self.articles.clone(),
            last_updated_unix: self.last_updated_unix,
            read_article_ids: self.read_ids.clone(),
        }
    }

    pub fn unread_count(&self) -> usize {
        self.articles
            .iter()
            .filter(|a| !self.read_ids.contains(&a.id))
            .count()
    }

    pub fn is_read(&self, id: &str) -> bool {
        self.read_ids.contains(id)
    }

    pub fn selected_article(&self) -> Option<&NewsArticle> {
        self.articles.get(self.news_selected)
    }

    pub fn active_table(&self) -> Option<&CompetitionTable> {
        match self.view {
            ViewMode::FullTable(Competition::PremierLeague) => self.premier_league.as_ref(),
            ViewMode::FullTable(Competition::ChampionsLeague) => self.champions_league.as_ref(),
            ViewMode::Dashboard => None,
        }
    }

    pub fn team_terms(&self) -> Vec<String> {
        let mut terms = vec![self.config.team.clone()];
        for table in [&self.premier_league, &self.champions_league]
            .into_iter()
            .flatten()
        {
            if let Some(row) = table.find_team(&self.config.team) {
                if !terms.iter().any(|t| t.eq_ignore_ascii_case(&row.short_name)) {
                    terms.push(row.short_name.clone());
                }
                if !terms.iter().any(|t| t.eq_ignore_ascii_case(&row.name)) {
                    terms.push(row.name.clone());
                }
            }
        }
        terms
    }

    pub fn filtered_picker_teams(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        for table in [&self.premier_league, &self.champions_league]
            .into_iter()
            .flatten()
        {
            for row in &table.rows {
                names.insert(row.name.clone());
            }
        }
        if names.is_empty() {
            for fallback in [
                "Arsenal",
                "Aston Villa",
                "Chelsea",
                "Liverpool",
                "Manchester City",
                "Manchester United",
                "Newcastle United",
                "Tottenham Hotspur",
                "Real Madrid",
                "Barcelona",
                "Bayern Munich",
                "Inter Milan",
                "Paris Saint-Germain",
            ] {
                names.insert(fallback.to_string());
            }
        }
        let q = self.team_query.trim().to_lowercase();
        names
            .into_iter()
            .filter(|n| q.is_empty() || n.to_lowercase().contains(&q))
            .collect()
    }

    pub fn move_down(&mut self) {
        if self.team_picker_open {
            let count = self.filtered_picker_teams().len();
            if count > 0 {
                self.team_picker_selected = (self.team_picker_selected + 1).min(count - 1);
            }
            return;
        }
        match self.view {
            ViewMode::Dashboard => {
                if !self.articles.is_empty() {
                    self.news_selected = (self.news_selected + 1).min(self.articles.len() - 1);
                }
            }
            ViewMode::FullTable(_) => {
                let len = self.active_table().map(|t| t.rows.len()).unwrap_or(0);
                if len > 0 {
                    self.table_selected = (self.table_selected + 1).min(len - 1);
                }
            }
        }
    }

    pub fn move_up(&mut self) {
        if self.team_picker_open {
            self.team_picker_selected = self.team_picker_selected.saturating_sub(1);
            return;
        }
        match self.view {
            ViewMode::Dashboard => {
                self.news_selected = self.news_selected.saturating_sub(1);
            }
            ViewMode::FullTable(_) => {
                self.table_selected = self.table_selected.saturating_sub(1);
            }
        }
    }

    pub fn open_full_table(&mut self, comp: Competition) {
        self.view = ViewMode::FullTable(comp);
        let team_idx = match comp {
            Competition::PremierLeague => self
                .premier_league
                .as_ref()
                .and_then(|t| t.find_team_index(&self.config.team)),
            Competition::ChampionsLeague => self
                .champions_league
                .as_ref()
                .and_then(|t| t.find_team_index(&self.config.team)),
        };
        self.table_selected = team_idx.unwrap_or(0);
    }

    pub fn toggle_selected_read(&mut self) -> AppAction {
        if let Some(article) = self.articles.get(self.news_selected) {
            let id = article.id.clone();
            if !self.read_ids.remove(&id) {
                self.read_ids.insert(id);
            }
            return AppAction::SaveState;
        }
        AppAction::None
    }

    pub fn mark_all_read(&mut self) -> AppAction {
        for a in &self.articles {
            self.read_ids.insert(a.id.clone());
        }
        AppAction::SaveState
    }

    pub fn open_selected_article(&mut self) -> AppAction {
        if let Some(article) = self.articles.get(self.news_selected) {
            let url = article.url.clone();
            self.read_ids.insert(article.id.clone());
            if !url.is_empty() {
                return AppAction::OpenUrl(url);
            }
            return AppAction::SaveState;
        }
        AppAction::None
    }

    pub fn confirm_team_picker(&mut self) -> Vec<AppAction> {
        let candidates = self.filtered_picker_teams();
        let chosen = candidates
            .get(self.team_picker_selected)
            .cloned()
            .or_else(|| {
                let trimmed = self.team_query.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            });
        self.team_picker_open = false;
        self.team_query.clear();
        self.team_picker_selected = 0;

        if let Some(team) = chosen {
            if !team.eq_ignore_ascii_case(&self.config.team) {
                self.config.team = team;
                self.news_selected = 0;
                return vec![AppAction::SaveConfig, AppAction::Refresh];
            }
            return vec![AppAction::SaveConfig];
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_article(id: &str, url: &str) -> NewsArticle {
        NewsArticle {
            id: id.to_string(),
            title: format!("Headline {id}"),
            url: url.to_string(),
            source: "BBC".to_string(),
            summary: "Summary".to_string(),
            published_unix: Some(1_700_000_000),
        }
    }

    #[test]
    fn read_unread_and_open_article_transitions() {
        let mut cache = AppStateCache::default();
        cache.articles = vec![
            sample_article("a1", "https://example.com/1"),
            sample_article("a2", "https://example.com/2"),
        ];
        let mut app = App::new(Config::default(), cache, false);
        assert_eq!(app.unread_count(), 2);

        app.move_down();
        assert_eq!(app.news_selected, 1);

        let action = app.open_selected_article();
        assert_eq!(action, AppAction::OpenUrl("https://example.com/2".to_string()));
        assert_eq!(app.unread_count(), 1);
        assert!(app.is_read("a2"));

        app.toggle_selected_read();
        assert_eq!(app.unread_count(), 2);

        app.mark_all_read();
        assert_eq!(app.unread_count(), 0);
    }

    #[test]
    fn team_picker_updates_config_and_triggers_refresh() {
        let mut app = App::new(Config::default(), AppStateCache::default(), true);
        app.team_query = "Liverpool".to_string();
        let actions = app.confirm_team_picker();
        assert_eq!(app.config.team, "Liverpool");
        assert!(!app.team_picker_open);
        assert_eq!(actions, vec![AppAction::SaveConfig, AppAction::Refresh]);
    }
}
```

- [ ] **Step 2: Export `app` in `src/lib.rs` and run tests**

```rust
pub mod app;
pub mod config;
pub mod news;
pub mod standings;
pub mod state;

pub const PLUGIN_ID: &str = "sustentabilitas.touchline";
```

Run: `cargo test`
Expected: `8 passed; 0 failed`

- [ ] **Step 3: Commit**

```bash
git add src/app.rs src/lib.rs
git commit -m "feat: add TUI state machine and navigation reducer"
```

---

### Task 6: Ratatui Dashboard, Full Tables & Team Picker UI

**Files:**
- Create: `src/ui.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Implement `src/ui.rs`**

```rust
use crate::app::{App, ViewMode};
use crate::news::relative_age;
use crate::standings::{Competition, CompetitionTable};
use chrono::Utc;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::Frame;

pub fn draw(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(1),
        ])
        .split(frame.area());

    draw_header(frame, app, chunks[0]);
    match app.view {
        ViewMode::Dashboard => draw_dashboard(frame, app, chunks[1]),
        ViewMode::FullTable(comp) => draw_full_table(frame, app, comp, chunks[1]),
    }
    draw_footer(frame, app, chunks[2]);

    if app.team_picker_open {
        draw_team_picker(frame, app);
    }
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let now = Utc::now().timestamp();
    let status = if app.refreshing {
        "Refreshing...".to_string()
    } else if let Some(ts) = app.last_updated_unix {
        format!("Updated {}", relative_age(Some(ts), now))
    } else {
        "Not synced yet".to_string()
    };

    let unread = app.unread_count();
    let line = Line::from(vec![
        Span::styled(
            " TOUCHLINE ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(
            app.config.team.as_str(),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  ·  "),
        Span::styled(
            format!("● {unread} unread"),
            Style::default().fg(if unread > 0 { Color::Green } else { Color::DarkGray }),
        ),
        Span::raw("  ·  "),
        Span::styled(status, Style::default().fg(Color::Gray)),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_dashboard(frame: &mut Frame, app: &App, area: Rect) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(11), Constraint::Min(8)])
        .split(area);

    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(sections[0]);

    draw_league_card(
        frame,
        " Premier League [1] ",
        app.premier_league.as_ref(),
        &app.config.team,
        cards[0],
    );
    draw_league_card(
        frame,
        " Champions League [2] ",
        app.champions_league.as_ref(),
        &app.config.team,
        cards[1],
    );
    draw_news_panel(frame, app, sections[1]);
}

fn draw_league_card(
    frame: &mut Frame,
    title: &str,
    table: Option<&CompetitionTable>,
    team: &str,
    area: Rect,
) {
    let block = Block::default().title(title).borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(table) = table else {
        frame.render_widget(
            Paragraph::new("Loading standings...").style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    };

    let mut lines: Vec<Line> = Vec::new();
    if let Some(row) = table.find_team(team) {
        let gd_str = if row.gd >= 0 {
            format!("+{}", row.gd)
        } else {
            format!("{}", row.gd)
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("#{} ", row.rank),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                &row.short_name,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "  {} pts  (P{} {}W {}D {}L  GD {})",
                    row.points, row.played, row.won, row.drawn, row.lost, gd_str
                ),
                Style::default().fg(Color::Cyan),
            ),
        ]));
    } else {
        lines.push(Line::from(Span::styled(
            format!("{team} — Not in competition"),
            Style::default().fg(Color::DarkGray),
        )));
    }

    lines.push(Line::from(Span::styled(
        "  Pos Team                 P   GD  Pts",
        Style::default().fg(Color::DarkGray),
    )));

    for (row, is_club) in table.context_rows(team, 5) {
        let marker = if is_club { ">" } else { " " };
        let gd_str = if row.gd >= 0 {
            format!("+{}", row.gd)
        } else {
            format!("{}", row.gd)
        };
        let style = if is_club {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        lines.push(Line::from(Span::styled(
            format!(
                "{marker} {:>2}  {:<18} {:>2} {:>4}  {:>3}",
                row.rank,
                truncate(&row.short_name, 18),
                row.played,
                gd_str,
                row.points
            ),
            style,
        )));
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_news_panel(frame: &mut Frame, app: &App, area: Rect) {
    let title = format!(" Team News ({}) ", app.config.team);
    let block = Block::default().title(title).borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let splits = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(4), Constraint::Length(3)])
        .split(inner);

    if app.articles.is_empty() {
        let msg = if app.refreshing {
            "Fetching team news feeds..."
        } else {
            "No articles matched yet. Press [r] to refresh or [t] to switch team."
        };
        frame.render_widget(
            Paragraph::new(msg).style(Style::default().fg(Color::DarkGray)),
            splits[0],
        );
        return;
    }

    let now = Utc::now().timestamp();
    let max_title = splits[0].width.saturating_sub(28) as usize;
    let items: Vec<ListItem> = app
        .articles
        .iter()
        .map(|article| {
            let unread = !app.is_read(&article.id);
            let dot = if unread { "● " } else { "  " };
            let dot_style = if unread {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            let title_style = if unread {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            let age = relative_age(article.published_unix, now);
            ListItem::new(Line::from(vec![
                Span::styled(dot, dot_style),
                Span::styled(truncate(&article.title, max_title.max(20)), title_style),
                Span::raw("  "),
                Span::styled(
                    format!("[{}]", article.source),
                    Style::default().fg(Color::Cyan),
                ),
                Span::raw(" "),
                Span::styled(age, Style::default().fg(Color::DarkGray)),
            ]))
        })
        .collect();

    let list = List::new(items).highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    );
    let mut state = ListState::default();
    state.select(Some(app.news_selected));
    frame.render_stateful_widget(list, splits[0], &mut state);

    if let Some(sel) = app.selected_article() {
        let preview = vec![
            Line::from(Span::styled(
                truncate(&sel.summary, splits[1].width as usize),
                Style::default().fg(Color::Gray),
            )),
            Line::from(Span::styled(&sel.url, Style::default().fg(Color::Blue))),
        ];
        frame.render_widget(
            Paragraph::new(preview)
                .block(Block::default().borders(Borders::TOP))
                .wrap(Wrap { trim: true }),
            splits[1],
        );
    }
}

fn draw_full_table(frame: &mut Frame, app: &App, comp: Competition, area: Rect) {
    let title = format!(" {} — Full Table ([Esc] Back) ", comp.title());
    let block = Block::default().title(title).borders(Borders::ALL);
    let Some(table) = app.active_table() else {
        frame.render_widget(Paragraph::new("Loading table...").block(block), area);
        return;
    };

    let matched = table.find_team_index(&app.config.team);
    let header = Row::new(["Pos", "Club", "P", "W", "D", "L", "GF", "GA", "GD", "Pts"])
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );

    let rows: Vec<Row> = table
        .rows
        .iter()
        .enumerate()
        .map(|(idx, r)| {
            let zone_color = zone_color(comp, r.rank);
            let is_club = matched == Some(idx);
            let style = if is_club {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            let gd = if r.gd >= 0 {
                format!("+{}", r.gd)
            } else {
                format!("{}", r.gd)
            };
            Row::new([
                Cell::from(format!("{:>2}", r.rank)).style(Style::default().fg(zone_color)),
                Cell::from(r.name.as_str()),
                Cell::from(r.played.to_string()),
                Cell::from(r.won.to_string()),
                Cell::from(r.drawn.to_string()),
                Cell::from(r.lost.to_string()),
                Cell::from(r.gf.to_string()),
                Cell::from(r.ga.to_string()),
                Cell::from(gd),
                Cell::from(r.points.to_string()),
            ])
            .style(style)
        })
        .collect();

    let widths = [
        Constraint::Length(4),
        Constraint::Min(22),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(5),
        Constraint::Length(5),
    ];

    let widget = Table::new(rows, widths)
        .header(header)
        .block(block)
        .row_highlight_style(Style::default().bg(Color::DarkGray));

    let mut state = TableState::default();
    state.select(Some(app.table_selected));
    frame.render_stateful_widget(widget, area, &mut state);
}

fn zone_color(comp: Competition, rank: u32) -> Color {
    match comp {
        Competition::PremierLeague => match rank {
            1..=4 => Color::Green,
            5 => Color::Blue,
            18..=20 => Color::Red,
            _ => Color::Gray,
        },
        Competition::ChampionsLeague => match rank {
            1..=8 => Color::Green,
            9..=24 => Color::Cyan,
            _ => Color::Red,
        },
    }
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![Span::styled(
        " [1] PL  [2] UCL  [Enter] Open  [m] Read  [M] All Read  [t] Team  [r] Refresh  [q] Quit ",
        Style::default().fg(Color::DarkGray),
    )];
    if !app.warnings.is_empty() {
        spans.push(Span::styled(
            format!("  ⚠ {}", app.warnings.join(" | ")),
            Style::default().fg(Color::Yellow),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_team_picker(frame: &mut Frame, app: &App) {
    let area = centered_rect(56, 65, frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .title(" Choose Club ([Enter] Confirm · [Esc] Cancel) ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let splits = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(4)])
        .split(inner);

    let input = Paragraph::new(format!("> {}", app.team_query))
        .block(Block::default().title(" Search / Club Name ").borders(Borders::ALL))
        .style(Style::default().fg(Color::Yellow));
    frame.render_widget(input, splits[0]);

    let candidates = app.filtered_picker_teams();
    let items: Vec<ListItem> = candidates
        .iter()
        .map(|name| ListItem::new(name.as_str()))
        .collect();
    let list = List::new(items).highlight_style(
        Style::default()
            .bg(Color::Cyan)
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
    );
    let mut state = ListState::default();
    if !candidates.is_empty() {
        state.select(Some(app.team_picker_selected.min(candidates.len() - 1)));
    }
    frame.render_stateful_widget(list, splits[1], &mut state);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}

fn truncate(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else if max_chars == 1 {
        "…".to_string()
    } else {
        let mut out: String = chars[..max_chars - 1].iter().collect();
        out.push('…');
        out
    }
}
```

- [ ] **Step 2: Export `ui` in `src/lib.rs` and verify compilation**

```rust
pub mod app;
pub mod config;
pub mod news;
pub mod standings;
pub mod state;
pub mod ui;

pub const PLUGIN_ID: &str = "sustentabilitas.touchline";
```

Run: `cargo check`
Expected: Compiles cleanly with exit code 0.

- [ ] **Step 3: Commit**

```bash
git add src/ui.rs src/lib.rs
git commit -m "feat: add Ratatui unified dashboard, full tables, and team picker UI"
```

---

### Task 7: Async TUI Event Loop, CLI Subcommands & Herdr TUI Verification

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Implement `src/main.rs`**

```rust
use anyhow::{Context, Result};
use chrono::Utc;
use clap::{Parser, Subcommand};
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use futures::StreamExt;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io;
use std::process::Command;
use std::time::Duration;
use tokio::sync::mpsc;
use touchline::app::{App, AppAction, ViewMode};
use touchline::config::{load_config, save_config, AppPaths, Config};
use touchline::news::{effective_feeds, fetch_feed, merge_and_sort_articles, NewsArticle};
use touchline::standings::{fetch_standings, Competition, CompetitionTable};
use touchline::state::{load_state, save_state};
use touchline::{ui, PLUGIN_ID};

#[derive(Parser)]
#[command(name = "touchline", version, about = "Herdr football tracker plugin")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Launch interactive Ratatui dashboard
    Tui,
    /// Open dashboard overlay pane via Herdr CLI
    Open,
    /// Open quick-glance popup pane via Herdr CLI
    Quick,
    /// Print one-line club standings & unread news summary
    Status,
}

enum BgEvent {
    Standings(Competition, Result<CompetitionTable, String>),
    News(Vec<NewsArticle>, Vec<String>),
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command.unwrap_or(Commands::Tui) {
        Commands::Tui => run_tui().await,
        Commands::Open => open_herdr_pane("dashboard"),
        Commands::Quick => open_herdr_pane("quick"),
        Commands::Status => run_status().await,
    }
}

fn build_http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("touchline/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .context("failed constructing HTTP client")
}

fn open_herdr_pane(entrypoint: &str) -> Result<()> {
    let herdr = std::env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".to_string());
    let status = Command::new(&herdr)
        .args([
            "plugin",
            "pane",
            "open",
            "--plugin",
            PLUGIN_ID,
            "--entrypoint",
            entrypoint,
        ])
        .status()
        .with_context(|| format!("failed invoking {herdr}"))?;
    if !status.success() {
        anyhow::bail!("herdr plugin pane open exited with status {status}");
    }
    Ok(())
}

async fn run_status() -> Result<()> {
    let paths = AppPaths::resolve();
    let (config, _) = load_config(&paths.config_file())?;
    let mut cache = load_state(&paths.state_file());
    let client = build_http_client()?;

    let (pl, ucl) = tokio::join!(
        fetch_standings(&client, Competition::PremierLeague),
        fetch_standings(&client, Competition::ChampionsLeague),
    );
    if let Ok(t) = pl {
        cache.premier_league = Some(t);
    }
    if let Ok(t) = ucl {
        cache.champions_league = Some(t);
    }

    let pl_str = cache
        .premier_league
        .as_ref()
        .and_then(|t| t.find_team(&config.team))
        .map(|r| format!("PL #{} ({} pts)", r.rank, r.points))
        .unwrap_or_else(|| "PL —".to_string());
    let ucl_str = cache
        .champions_league
        .as_ref()
        .and_then(|t| t.find_team(&config.team))
        .map(|r| format!("UCL #{} ({} pts)", r.rank, r.points))
        .unwrap_or_else(|| "UCL —".to_string());
    let unread = cache
        .articles
        .iter()
        .filter(|a| !cache.read_article_ids.contains(&a.id))
        .count();

    println!("{} | {} | {} | {} unread", config.team, pl_str, ucl_str, unread);
    let _ = save_state(&paths.state_file(), &cache);
    Ok(())
}

fn spawn_refresh(
    client: reqwest::Client,
    config: Config,
    team_terms: Vec<String>,
    tx: mpsc::UnboundedSender<BgEvent>,
) {
    let tx_pl = tx.clone();
    let c_pl = client.clone();
    tokio::spawn(async move {
        let res = fetch_standings(&c_pl, Competition::PremierLeague)
            .await
            .map_err(|e| format!("PL: {e}"));
        let _ = tx_pl.send(BgEvent::Standings(Competition::PremierLeague, res));
    });

    let tx_ucl = tx.clone();
    let c_ucl = client.clone();
    tokio::spawn(async move {
        let res = fetch_standings(&c_ucl, Competition::ChampionsLeague)
            .await
            .map_err(|e| format!("UCL: {e}"));
        let _ = tx_ucl.send(BgEvent::Standings(Competition::ChampionsLeague, res));
    });

    tokio::spawn(async move {
        let feeds = effective_feeds(&config);
        let mut handles = Vec::with_capacity(feeds.len());
        for feed in feeds {
            let c = client.clone();
            let terms = team_terms.clone();
            handles.push(tokio::spawn(async move {
                let name = feed.name.clone();
                (name, fetch_feed(&c, &feed, &terms).await)
            }));
        }
        let mut batches = Vec::new();
        let mut errs = Vec::new();
        for h in handles {
            if let Ok((name, res)) = h.await {
                match res {
                    Ok(items) => batches.push(items),
                    Err(_) => errs.push(format!("{name} failed")),
                }
            }
        }
        let merged = merge_and_sort_articles(batches);
        let _ = tx.send(BgEvent::News(merged, errs));
    });
}

fn open_in_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
}

async fn run_tui() -> Result<()> {
    let paths = AppPaths::resolve();
    let (config, existed) = load_config(&paths.config_file())?;
    let cache = load_state(&paths.state_file());
    let client = build_http_client()?;

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_event_loop(&mut terminal, &paths, config, cache, !existed, client).await;

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    res
}

async fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    paths: &AppPaths,
    config: Config,
    cache: touchline::state::AppStateCache,
    open_picker: bool,
    client: reqwest::Client,
) -> Result<()> {
    let mut app = App::new(config, cache, open_picker);
    let (tx, mut rx) = mpsc::unbounded_channel::<BgEvent>();
    let mut events = EventStream::new();

    let refresh_secs = app.config.refresh_interval_secs.max(30);
    let mut interval = tokio::time::interval(Duration::from_secs(refresh_secs));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut pending_tasks = 0usize;
    let trigger_refresh = |app: &mut App, pending: &mut usize| {
        app.refreshing = true;
        app.warnings.clear();
        *pending = 3;
        spawn_refresh(client.clone(), app.config.clone(), app.team_terms(), tx.clone());
    };

    trigger_refresh(&mut app, &mut pending_tasks);

    loop {
        terminal.draw(|f| ui::draw(f, &app))?;

        tokio::select! {
            _ = interval.tick() => {
                if !app.refreshing {
                    trigger_refresh(&mut app, &mut pending_tasks);
                }
            }
            Some(bg) = rx.recv() => {
                pending_tasks = pending_tasks.saturating_sub(1);
                match bg {
                    BgEvent::Standings(Competition::PremierLeague, Ok(t)) => {
                        app.premier_league = Some(t);
                        app.last_updated_unix = Some(Utc::now().timestamp());
                    }
                    BgEvent::Standings(Competition::ChampionsLeague, Ok(t)) => {
                        app.champions_league = Some(t);
                        app.last_updated_unix = Some(Utc::now().timestamp());
                    }
                    BgEvent::Standings(_, Err(msg)) => {
                        app.warnings.push(msg);
                    }
                    BgEvent::News(articles, errs) => {
                        if !articles.is_empty() || errs.is_empty() {
                            app.articles = articles;
                            app.news_selected = app.news_selected.min(app.articles.len().saturating_sub(1));
                        }
                        app.warnings.extend(errs);
                        app.last_updated_unix = Some(Utc::now().timestamp());
                    }
                }
                if pending_tasks == 0 {
                    app.refreshing = false;
                    let _ = save_state(&paths.state_file(), &app.to_state_cache());
                }
            }
            Some(Ok(ev)) = events.next() => {
                if let Event::Key(key) = ev {
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }
                    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                        break;
                    }
                    let actions = handle_key(&mut app, key.code);
                    for action in actions {
                        match action {
                            AppAction::None => {}
                            AppAction::Quit => return Ok(()),
                            AppAction::Refresh => trigger_refresh(&mut app, &mut pending_tasks),
                            AppAction::OpenUrl(url) => {
                                open_in_browser(&url);
                                let _ = save_state(&paths.state_file(), &app.to_state_cache());
                            }
                            AppAction::SaveConfig => {
                                let _ = save_config(&paths.config_file(), &app.config);
                            }
                            AppAction::SaveState => {
                                let _ = save_state(&paths.state_file(), &app.to_state_cache());
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn handle_key(app: &mut App, code: KeyCode) -> Vec<AppAction> {
    if app.team_picker_open {
        return match code {
            KeyCode::Esc => {
                app.team_picker_open = false;
                app.team_query.clear();
                Vec::new()
            }
            KeyCode::Enter => app.confirm_team_picker(),
            KeyCode::Down => {
                app.move_down();
                Vec::new()
            }
            KeyCode::Up => {
                app.move_up();
                Vec::new()
            }
            KeyCode::Backspace => {
                app.team_query.pop();
                app.team_picker_selected = 0;
                Vec::new()
            }
            KeyCode::Char(c) => {
                app.team_query.push(c);
                app.team_picker_selected = 0;
                Vec::new()
            }
            _ => Vec::new(),
        };
    }

    match code {
        KeyCode::Char('q') => vec![AppAction::Quit],
        KeyCode::Esc | KeyCode::Char('0') => {
            app.view = ViewMode::Dashboard;
            Vec::new()
        }
        KeyCode::Char('1') => {
            app.open_full_table(Competition::PremierLeague);
            Vec::new()
        }
        KeyCode::Char('2') => {
            app.open_full_table(Competition::ChampionsLeague);
            Vec::new()
        }
        KeyCode::Char('j') | KeyCode::Down => {
            app.move_down();
            Vec::new()
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.move_up();
            Vec::new()
        }
        KeyCode::Enter | KeyCode::Char('o') => {
            if app.view == ViewMode::Dashboard {
                vec![app.open_selected_article()]
            } else {
                Vec::new()
            }
        }
        KeyCode::Char('m') => vec![app.toggle_selected_read()],
        KeyCode::Char('M') => vec![app.mark_all_read()],
        KeyCode::Char('t') => {
            app.team_picker_open = true;
            app.team_query.clear();
            app.team_picker_selected = 0;
            Vec::new()
        }
        KeyCode::Char('r') => vec![AppAction::Refresh],
        _ => Vec::new(),
    }
}
```

- [ ] **Step 2: Build release binary, run tests, and verify Herdr TUI plugin integration**

Run: `cargo test && cargo build --release`
Expected: All Rust unit tests pass and `target/release/touchline` builds cleanly.

Run: `herdr plugin link . && herdr plugin action list --plugin sustentabilitas.touchline && herdr plugin action invoke sustentabilitas.touchline.status`
Expected: Plugin links cleanly, lists `open`, `quick`, `status` actions, and prints live `Arsenal | PL #... | UCL #... | ... unread` output.

- [ ] **Step 3: Commit**

```bash
git add src/main.rs
git commit -m "feat: wire async Tokio TUI event loop and Herdr CLI actions"
```

---

### Task 8: Herdr App Mod — RSS Parser & Data Module

**Files:**
- Create: `mod/rss.js`
- Create: `mod/data.js`
- Create: `mod/data.test.mjs`

- [ ] **Step 1: Create `mod/rss.js`**

```js
// Zero-dependency RSS 2.0 & Atom XML parser + team filter + deduplicator.

const ENTITIES = {
  "&amp;": "&",
  "&lt;": "<",
  "&gt;": ">",
  "&quot;": '"',
  "&#39;": "'",
  "&apos;": "'",
  "&nbsp;": " ",
};

function decodeEntities(str) {
  return String(str ?? "")
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1")
    .replace(/&(?:amp|lt|gt|quot|#39|apos|nbsp);/g, (m) => ENTITIES[m] ?? m)
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)))
    .replace(/&#x([0-9a-fA-F]+);/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
}

function stripHtml(str) {
  return decodeEntities(str).replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
}

function tagText(block, tag) {
  const re = new RegExp(`<${tag}(?:\\s[^>]*)?>([\\s\\S]*?)<\\/${tag}>`, "i");
  const m = re.exec(block);
  return m ? m[1] : "";
}

function atomLink(block) {
  const alt = /<link[^>]*rel=["']alternate["'][^>]*href=["']([^"']+)["'][^>]*\/?>/i.exec(block);
  if (alt) return decodeEntities(alt[1]);
  const any = /<link[^>]*href=["']([^"']+)["'][^>]*\/?>/i.exec(block);
  return any ? decodeEntities(any[1]) : "";
}

function hashId(input) {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(16).padStart(8, "0");
}

function normalizeUrl(url) {
  return String(url ?? "").trim().split("#")[0].replace(/\/+$/, "").toLowerCase();
}

export function matchesTeamTerms(title, summary, terms) {
  const hay = `${title} ${summary}`.toLowerCase();
  return terms
    .map((t) => String(t ?? "").trim().toLowerCase())
    .filter(Boolean)
    .some((t) => hay.includes(t));
}

export function parseFeedXml(sourceName, xml, filterByTeam, teamTerms) {
  const articles = [];
  const itemRe = /<item(?:\s[^>]*)?>([\s\S]*?)<\/item>/gi;
  let m;
  while ((m = itemRe.exec(xml)) !== null) {
    const block = m[1];
    const title = stripHtml(tagText(block, "title"));
    if (!title) continue;
    const url = decodeEntities(tagText(block, "link")).trim();
    const summary = stripHtml(tagText(block, "description"));
    if (filterByTeam && !matchesTeamTerms(title, summary, teamTerms)) continue;
    const pubRaw = tagText(block, "pubDate") || tagText(block, "dc:date");
    const parsed = pubRaw ? Date.parse(pubRaw.trim()) : NaN;
    const publishedUnix = Number.isFinite(parsed) ? Math.floor(parsed / 1000) : null;
    const id = hashId(normalizeUrl(url) || title.toLowerCase());
    articles.push({ id, title, url, source: sourceName, summary, publishedUnix });
  }

  if (articles.length === 0) {
    const entryRe = /<entry(?:\s[^>]*)?>([\s\S]*?)<\/entry>/gi;
    while ((m = entryRe.exec(xml)) !== null) {
      const block = m[1];
      const title = stripHtml(tagText(block, "title"));
      if (!title) continue;
      const url = atomLink(block);
      const summary = stripHtml(tagText(block, "summary") || tagText(block, "content"));
      if (filterByTeam && !matchesTeamTerms(title, summary, teamTerms)) continue;
      const pubRaw = tagText(block, "published") || tagText(block, "updated");
      const parsed = pubRaw ? Date.parse(pubRaw.trim()) : NaN;
      const publishedUnix = Number.isFinite(parsed) ? Math.floor(parsed / 1000) : null;
      const id = hashId(normalizeUrl(url) || title.toLowerCase());
      articles.push({ id, title, url, source: sourceName, summary, publishedUnix });
    }
  }

  return articles;
}

export function mergeAndSortArticles(batches) {
  const seenIds = new Set();
  const seenTitles = new Set();
  const out = [];
  for (const batch of batches) {
    for (const a of batch) {
      const normTitle = a.title.trim().toLowerCase();
      if (!seenIds.has(a.id) && !seenTitles.has(normTitle)) {
        seenIds.add(a.id);
        seenTitles.add(normTitle);
        out.push(a);
      }
    }
  }
  out.sort((a, b) => (b.publishedUnix ?? 0) - (a.publishedUnix ?? 0) || a.title.localeCompare(b.title));
  return out;
}

export function relativeAge(publishedUnix, nowUnix = Math.floor(Date.now() / 1000)) {
  if (!publishedUnix) return "";
  const diff = Math.max(0, nowUnix - publishedUnix);
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}
```

- [ ] **Step 2: Create `mod/data.js`**

```js
import { parseFeedXml, mergeAndSortArticles } from "./rss.js";

export const PL_URL = "https://site.api.espn.com/apis/v2/sports/soccer/eng.1/standings";
export const UCL_URL = "https://site.api.espn.com/apis/v2/sports/soccer/uefa.champions/standings";

const CONFIG_KEY = "touchline:config";
const CACHE_KEY = "touchline:cache";
const READ_KEY = "touchline:readIds";

export function defaultFeedsForTeam(team) {
  const q = encodeURIComponent(team.trim());
  return [
    { name: "BBC Sport", url: "https://feeds.bbci.co.uk/sport/football/rss.xml", filterByTeam: true },
    { name: "Guardian", url: "https://www.theguardian.com/football/rss", filterByTeam: true },
    { name: "Sky Sports", url: "https://www.skysports.com/rss/12040", filterByTeam: true },
    {
      name: "Google News",
      url: `https://news.google.com/rss/search?q=${q}+football+OR+%22premier+league%22+OR+%22champions+league%22&hl=en-GB&gl=GB&ceid=GB:en`,
      filterByTeam: false,
    },
  ];
}

export function parseEspnStandings(competition, json) {
  const rows = [];
  for (const child of json?.children ?? []) {
    const entries = child?.standings?.entries ?? [];
    entries.forEach((entry, idx) => {
      const team = entry?.team;
      if (!team) return;
      const stats = entry?.stats ?? [];
      const statNum = (name) => {
        const s = stats.find((item) => item.name === name);
        if (!s) return 0;
        if (typeof s.value === "number") return Math.round(s.value);
        const parsed = parseInt(s.displayValue, 10);
        return Number.isFinite(parsed) ? parsed : 0;
      };
      const rank = statNum("rank") || idx + 1;
      rows.push({
        rank,
        name: team.displayName ?? "Unknown",
        shortName: team.shortDisplayName ?? team.displayName ?? "Unknown",
        abbr: team.abbreviation ?? "",
        played: statNum("gamesPlayed"),
        won: statNum("wins"),
        drawn: statNum("ties"),
        lost: statNum("losses"),
        gf: statNum("pointsFor"),
        ga: statNum("pointsAgainst"),
        gd: statNum("pointDifferential"),
        points: statNum("points"),
      });
    });
  }
  rows.sort((a, b) => a.rank - b.rank);
  return { competition, rows };
}

export function findTeamIndex(table, query) {
  const q = String(query ?? "").trim().toLowerCase();
  if (!q || !table?.rows?.length) return -1;
  const exact = table.rows.findIndex(
    (r) =>
      r.name.toLowerCase() === q ||
      r.shortName.toLowerCase() === q ||
      r.abbr.toLowerCase() === q
  );
  if (exact !== -1) return exact;
  return table.rows.findIndex(
    (r) =>
      r.name.toLowerCase().includes(q) ||
      r.shortName.toLowerCase().includes(q) ||
      q.includes(r.shortName.toLowerCase())
  );
}

export function contextRows(table, query, window = 5) {
  const rows = table?.rows ?? [];
  if (!rows.length) return [];
  const idx = findTeamIndex(table, query);
  const take = Math.min(window, rows.length);
  const start =
    idx === -1 ? 0 : Math.min(Math.max(0, idx - Math.floor(take / 2)), rows.length - take);
  return rows.slice(start, start + take).map((row, offset) => ({
    row,
    isClub: start + offset === idx,
  }));
}

export function loadConfig() {
  try {
    const raw = localStorage.getItem(CONFIG_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      return {
        team: parsed.team || "Arsenal",
        useDefaultFeeds: parsed.useDefaultFeeds ?? true,
        customFeeds: Array.isArray(parsed.customFeeds) ? parsed.customFeeds : [],
      };
    }
  } catch {}
  return { team: "Arsenal", useDefaultFeeds: true, customFeeds: [] };
}

export function saveConfig(cfg) {
  try {
    localStorage.setItem(CONFIG_KEY, JSON.stringify(cfg));
  } catch {}
}

export function loadCache() {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
    if (raw) return JSON.parse(raw);
  } catch {}
  return { pl: null, ucl: null, articles: [], lastUpdated: null };
}

export function saveCache(cache) {
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(cache));
  } catch {}
}

export function loadReadIds() {
  try {
    const raw = localStorage.getItem(READ_KEY);
    if (raw) return new Set(JSON.parse(raw));
  } catch {}
  return new Set();
}

export function saveReadIds(set) {
  try {
    localStorage.setItem(READ_KEY, JSON.stringify([...set]));
  } catch {}
}

export async function fetchAllData(config, existingPl, existingUcl) {
  const warnings = [];
  const fetchTable = async (comp, url) => {
    try {
      const res = await fetch(url);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return parseEspnStandings(comp, await res.json());
    } catch {
      warnings.push(`${comp} failed`);
      return null;
    }
  };

  const [pl, ucl] = await Promise.all([
    fetchTable("PL", PL_URL),
    fetchTable("UCL", UCL_URL),
  ]);

  const effectivePl = pl ?? existingPl;
  const effectiveUcl = ucl ?? existingUcl;
  const terms = [config.team];
  for (const t of [effectivePl, effectiveUcl]) {
    const idx = findTeamIndex(t, config.team);
    if (idx !== -1) {
      const r = t.rows[idx];
      if (!terms.some((x) => x.toLowerCase() === r.shortName.toLowerCase())) terms.push(r.shortName);
      if (!terms.some((x) => x.toLowerCase() === r.name.toLowerCase())) terms.push(r.name);
    }
  }

  const feeds = [
    ...(config.useDefaultFeeds ? defaultFeedsForTeam(config.team) : []),
    ...(config.customFeeds ?? []),
  ];

  const batches = await Promise.all(
    feeds.map(async (f) => {
      try {
        const res = await fetch(f.url);
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return parseFeedXml(f.name, await res.text(), Boolean(f.filterByTeam), terms);
      } catch {
        warnings.push(`${f.name} failed`);
        return [];
      }
    })
  );

  const articles = mergeAndSortArticles(batches);
  return {
    pl: effectivePl,
    ucl: effectiveUcl,
    articles,
    warnings,
    lastUpdated: Math.floor(Date.now() / 1000),
  };
}
```

- [ ] **Step 3: Write `mod/data.test.mjs` and run with `node --test`**

```js
import test from "node:test";
import assert from "node:assert/strict";
import { parseFeedXml, mergeAndSortArticles } from "./rss.js";
import { parseEspnStandings, findTeamIndex, contextRows } from "./data.js";

test("parses RSS 2.0 and Atom feeds with team filtering and deduplication", () => {
  const rss = `<rss><channel>
    <item><title>Arsenal win derby</title><link>https://ex.com/1</link><description>Big win</description><pubDate>Fri, 19 Dec 2026 10:00:00 GMT</pubDate></item>
    <item><title>Chelsea draw</title><link>https://ex.com/2</link><description>Quiet game</description><pubDate>Fri, 19 Dec 2026 11:00:00 GMT</pubDate></item>
  </channel></rss>`;
  const atom = `<feed>
    <entry><title>Arsenal UCL preview</title><link rel="alternate" href="https://ex.com/3"/><updated>2026-12-19T12:00:00Z</updated><summary>Away trip</summary></entry>
  </feed>`;
  const a = parseFeedXml("BBC", rss, true, ["Arsenal"]);
  const b = parseFeedXml("Blog", atom, false, ["Arsenal"]);
  assert.equal(a.length, 1);
  assert.equal(b.length, 1);
  const merged = mergeAndSortArticles([a, b, a]);
  assert.equal(merged.length, 2);
  assert.equal(merged[0].title, "Arsenal UCL preview");
});

test("parses ESPN JSON standings and resolves club context window", () => {
  const sample = {
    children: [{
      standings: {
        entries: [
          { team: { displayName: "Arsenal", shortDisplayName: "Arsenal", abbreviation: "ARS" }, stats: [{ name: "rank", value: 1 }, { name: "points", value: 34 }, { name: "pointDifferential", value: 13 }] },
          { team: { displayName: "Manchester City", shortDisplayName: "Man City", abbreviation: "MCI" }, stats: [{ name: "rank", value: 2 }, { name: "points", value: 30 }, { name: "pointDifferential", value: 10 }] },
        ],
      },
    }],
  };
  const table = parseEspnStandings("PL", sample);
  assert.equal(findTeamIndex(table, "arsenal"), 0);
  assert.equal(findTeamIndex(table, "Man City"), 1);
  const ctx = contextRows(table, "ARS", 2);
  assert.equal(ctx.length, 2);
  assert.equal(ctx[0].isClub, true);
});
```

Run: `node --test mod/data.test.mjs`
Expected: `2 passed; 0 failed`

- [ ] **Step 4: Commit**

```bash
git add mod/rss.js mod/data.js mod/data.test.mjs
git commit -m "feat(mod): add self-contained ESPN and RSS/Atom data modules with tests"
```

---

### Task 9: Herdr App Mod — Native GPUI View, Manifest, Installer & README

**Files:**
- Create: `mod/mod.json`
- Create: `mod/main.js`
- Create: `scripts/install-mod.sh`
- Create: `README.md`

- [ ] **Step 1: Create `mod/mod.json`**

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

- [ ] **Step 2: Create `mod/main.js`**

```js
import { View, div } from "gpui-kit";
import { v_flex, h_flex, InputState, Input, ScrollHandle } from "gpui-base";
import { theme, exec, checking, window as appWindow, props, closeOverlay } from "herdr";
import {
  loadConfig,
  saveConfig,
  loadCache,
  saveCache,
  loadReadIds,
  saveReadIds,
  fetchAllData,
  findTeamIndex,
  contextRows,
} from "./data.js";
import { relativeAge } from "./rss.js";

export default class TouchlineMod extends View {
  init(_props, cx) {
    this.config = loadConfig();
    const cache = loadCache();
    this.pl = cache.pl;
    this.ucl = cache.ucl;
    this.articles = cache.articles ?? [];
    this.lastUpdated = cache.lastUpdated;
    this.readIds = loadReadIds();

    this.view = "dashboard"; // "dashboard" | "pl" | "ucl"
    this.refreshing = false;
    this.warnings = [];
    this.mode = null; // null | "team" | "feed"
    this.input = null;
    this.scroll = ScrollHandle.new();
    this.handle = cx.focus_handle();

    if (checking()) return;

    this.refresh(cx);
    cx.timer.every(300_000, (cx) => {
      if (appWindow()?.visible === false) return;
      this.refresh(cx);
    });
  }

  refresh(cx) {
    if (this.refreshing) return;
    this.refreshing = true;
    this.warnings = [];
    cx.notify();
    const cfg = { ...this.config };
    const pl = this.pl;
    const ucl = this.ucl;
    cx.spawn(async (cx) => {
      const result = await fetchAllData(cfg, pl, ucl);
      this.pl = result.pl;
      this.ucl = result.ucl;
      if (result.articles.length > 0 || result.warnings.length === 0) {
        this.articles = result.articles;
      }
      this.warnings = result.warnings;
      this.lastUpdated = result.lastUpdated;
      this.refreshing = false;
      saveCache({
        pl: this.pl,
        ucl: this.ucl,
        articles: this.articles,
        lastUpdated: this.lastUpdated,
      });
      cx.notify();
    });
  }

  openInput(mode, initialValue, cx) {
    if (this.input) {
      this.input.release();
      this.input = null;
    }
    this.mode = mode;
    this.input = InputState.new({ value: initialValue });
    this.input.on("submit", (_e, cx) => this.submitInput(cx));
    this.input.focus();
    cx.notify();
  }

  closeInput(cx) {
    if (this.input) {
      this.input.blur();
      this.input.release();
      this.input = null;
    }
    this.mode = null;
    cx.notify();
  }

  submitInput(cx) {
    const val = (this.input?.value() ?? "").trim();
    const mode = this.mode;
    this.closeInput(cx);
    if (!val) return;
    if (mode === "team") {
      this.config = { ...this.config, team: val };
      saveConfig(this.config);
      this.refresh(cx);
    } else if (mode === "feed") {
      const host = val.replace(/^https?:\/\//i, "").split("/")[0] || "Custom";
      const customFeeds = [
        ...(this.config.customFeeds ?? []),
        { name: host, url: val, filterByTeam: false },
      ];
      this.config = { ...this.config, customFeeds };
      saveConfig(this.config);
      this.refresh(cx);
    }
  }

  openArticle(article, cx) {
    this.readIds.add(article.id);
    saveReadIds(this.readIds);
    cx.notify();
    if (!article.url) return;
    cx.spawn(async () => {
      try {
        await exec("open", [article.url]);
      } catch {
        try {
          await exec("xdg-open", [article.url]);
        } catch {}
      }
    });
  }

  toggleRead(id, cx) {
    if (this.readIds.has(id)) this.readIds.delete(id);
    else this.readIds.add(id);
    saveReadIds(this.readIds);
    cx.notify();
  }

  markAllRead(cx) {
    for (const a of this.articles) this.readIds.add(a.id);
    saveReadIds(this.readIds);
    cx.notify();
  }

  renderLeagueCard(t, id, title, table, targetView) {
    const idx = findTeamIndex(table, this.config.team);
    const club = idx !== -1 ? table.rows[idx] : null;
    const rows = contextRows(table, this.config.team, 5);
    const gdFmt = (n) => (n >= 0 ? `+${n}` : `${n}`);

    return v_flex()
      .id(id)
      .flex_1()
      .p(10)
      .gap(6)
      .rounded(8)
      .bg(t.background)
      .border_1()
      .border_color(t.border)
      .cursor_pointer()
      .hover((s) => s.border_color(t.accent))
      .on_click((_e, cx) => {
        this.view = targetView;
        cx.notify();
      })
      .child(
        h_flex()
          .justify_between()
          .items_center()
          .child(div().text_size(12).font_semibold().text_color(t.muted).child(title))
          .child(div().text_size(11).text_color(t.dim).child("Full table →"))
      )
      .child(
        club
          ? h_flex()
              .gap(8)
              .items_center()
              .child(div().text_size(15).font_semibold().text_color(t.accent).child(`#${club.rank}`))
              .child(div().text_size(13).font_semibold().text_color(t.foreground).child(club.shortName))
              .child(
                div()
                  .text_size(11.5)
                  .text_color(t.muted)
                  .child(`${club.points} pts · P${club.played} (${club.won}W ${club.drawn}D ${club.lost}L) · GD ${gdFmt(club.gd)}`)
              )
          : div()
              .text_size(12)
              .text_color(t.dim)
              .child(table ? `${this.config.team} — Not in competition` : "Loading standings...")
      )
      .children(
        rows.map(({ row, isClub }) =>
          h_flex()
            .px(6)
            .py(2)
            .rounded(4)
            .bg(isClub ? t.selected : t.background)
            .justify_between()
            .text_size(11.5)
            .child(
              h_flex()
                .gap(8)
                .child(div().w(20).text_color(isClub ? t.accent : t.dim).child(`${row.rank}`))
                .child(
                  div()
                    .text_color(isClub ? t.foreground : t.muted)
                    .when(isClub, (el) => el.font_semibold())
                    .child(row.shortName)
                )
            )
            .child(
              h_flex()
                .gap(10)
                .text_color(isClub ? t.foreground : t.dim)
                .child(div().w(20).child(`${row.played}`))
                .child(div().w(28).child(gdFmt(row.gd)))
                .child(div().w(24).font_semibold().child(`${row.points}`))
            )
        )
      );
  }

  renderFullTable(t, title, table, comp) {
    const idx = findTeamIndex(table, this.config.team);
    const gdFmt = (n) => (n >= 0 ? `+${n}` : `${n}`);
    const zoneColor = (rank) => {
      if (comp === "pl") {
        if (rank <= 4) return t.done;
        if (rank === 5) return t.accent;
        if (rank >= 18) return t.blocked;
        return t.dim;
      }
      if (rank <= 8) return t.done;
      if (rank <= 24) return t.accent;
      return t.blocked;
    };

    return v_flex()
      .flex_1()
      .min_h(0)
      .gap(8)
      .child(
        h_flex()
          .justify_between()
          .items_center()
          .child(div().text_size(14).font_semibold().child(title))
          .child(
            div()
              .id("tl-back")
              .px(10)
              .py(4)
              .rounded(6)
              .bg(t.raised)
              .border_1()
              .border_color(t.border)
              .text_size(12)
              .cursor_pointer()
              .hover((s) => s.bg(t.hover))
              .on_click((_e, cx) => {
                this.view = "dashboard";
                cx.notify();
              })
              .child("← Back to Dashboard")
          )
      )
      .child(
        v_flex()
          .id("tl-table-scroll")
          .flex_1()
          .min_h(0)
          .overflow_y_scrollbar()
          .track_scroll(this.scroll)
          .rounded(8)
          .bg(t.background)
          .border_1()
          .border_color(t.border)
          .p(8)
          .gap(2)
          .children(
            (table?.rows ?? []).map((row, i) => {
              const isClub = i === idx;
              return h_flex()
                .px(8)
                .py(4)
                .rounded(5)
                .bg(isClub ? t.selected : t.background)
                .justify_between()
                .text_size(12)
                .child(
                  h_flex()
                    .gap(10)
                    .child(div().w(24).font_semibold().text_color(zoneColor(row.rank)).child(`${row.rank}`))
                    .child(
                      div()
                        .text_color(isClub ? t.foreground : t.muted)
                        .when(isClub, (el) => el.font_semibold())
                        .child(row.name)
                    )
                )
                .child(
                  h_flex()
                    .gap(12)
                    .text_color(isClub ? t.foreground : t.dim)
                    .child(div().w(22).child(`${row.played}`))
                    .child(div().w(22).child(`${row.won}`))
                    .child(div().w(22).child(`${row.drawn}`))
                    .child(div().w(22).child(`${row.lost}`))
                    .child(div().w(30).child(gdFmt(row.gd)))
                    .child(div().w(28).font_semibold().text_color(t.foreground).child(`${row.points}`))
                );
            })
          )
      );
  }

  render() {
    const t = theme();
    const p = props() ?? {};
    const unread = this.articles.filter((a) => !this.readIds.has(a.id)).length;
    const statusText = this.refreshing
      ? "Refreshing..."
      : this.lastUpdated
        ? `Updated ${relativeAge(this.lastUpdated)}`
        : "Syncing...";

    const pillBtn = (id, label, onClick) =>
      div()
        .id(id)
        .px(8)
        .py(4)
        .rounded(6)
        .bg(t.raised)
        .border_1()
        .border_color(t.border)
        .text_size(11.5)
        .text_color(t.foreground)
        .cursor_pointer()
        .hover((s) => s.bg(t.hover))
        .on_click(onClick)
        .child(label);

    return v_flex()
      .id("touchline-root")
      .track_focus(this.handle)
      .size_full()
      .min_h(0)
      .p(14)
      .gap(10)
      .bg(t.surface)
      .text_color(t.foreground)
      .child(
        h_flex()
          .justify_between()
          .items_center()
          .child(
            h_flex()
              .gap(8)
              .items_center()
              .child(div().text_size(14).font_semibold().text_color(t.accent).child("TOUCHLINE"))
              .child(pillBtn("tl-team-btn", `Club: ${this.config.team}`, (_e, cx) => this.openInput("team", this.config.team, cx)))
              .child(div().text_size(11.5).text_color(unread > 0 ? t.done : t.dim).child(`● ${unread} unread`))
              .child(div().text_size(11).text_color(t.dim).child(statusText))
          )
          .child(
            h_flex()
              .gap(6)
              .child(pillBtn("tl-add-feed", "+ Feed", (_e, cx) => this.openInput("feed", "", cx)))
              .child(pillBtn("tl-mark-all", "Mark Read", (_e, cx) => this.markAllRead(cx)))
              .child(pillBtn("tl-refresh", "Refresh", (_e, cx) => this.refresh(cx)))
              .when(Boolean(p.overlay), (el) =>
                el.child(pillBtn("tl-close", "✕", () => closeOverlay(p.overlay)))
              )
          )
      )
      .when(Boolean(this.mode && this.input), (el) =>
        el.child(
          h_flex()
            .gap(8)
            .items_center()
            .p(8)
            .rounded(8)
            .bg(t.background)
            .border_1()
            .border_color(t.accent)
            .child(
              div()
                .text_size(12)
                .text_color(t.muted)
                .child(this.mode === "team" ? "Club name:" : "RSS/Atom URL:")
            )
            .child(
              Input.new(this.input)
                .flex_1()
                .h(28)
                .px(8)
                .rounded(6)
                .bg(t.surface)
                .border_1()
                .border_color(t.input)
                .text_size(12)
                .text_color(t.foreground)
            )
            .child(pillBtn("tl-input-save", "Save", (_e, cx) => this.submitInput(cx)))
            .child(pillBtn("tl-input-cancel", "Cancel", (_e, cx) => this.closeInput(cx)))
        )
      )
      .when(this.view === "pl", (el) => el.child(this.renderFullTable(t, "Premier League", this.pl, "pl")))
      .when(this.view === "ucl", (el) => el.child(this.renderFullTable(t, "UEFA Champions League", this.ucl, "ucl")))
      .when(this.view === "dashboard", (el) =>
        el
          .child(
            h_flex()
              .gap(10)
              .child(this.renderLeagueCard(t, "tl-pl-card", "Premier League", this.pl, "pl"))
              .child(this.renderLeagueCard(t, "tl-ucl-card", "Champions League", this.ucl, "ucl"))
          )
          .child(
            v_flex()
              .flex_1()
              .min_h(0)
              .rounded(8)
              .bg(t.background)
              .border_1()
              .border_color(t.border)
              .p(10)
              .gap(6)
              .child(
                h_flex()
                  .justify_between()
                  .child(div().text_size(12).font_semibold().text_color(t.muted).child(`Team News (${this.config.team})`))
                  .when(this.warnings.length > 0, (w) =>
                    w.child(div().text_size(11).text_color(t.blocked).child(`⚠ ${this.warnings.join(" · ")}`))
                  )
              )
              .child(
                v_flex()
                  .id("tl-news-scroll")
                  .flex_1()
                  .min_h(0)
                  .overflow_y_scrollbar()
                  .track_scroll(this.scroll)
                  .gap(4)
                  .children(
                    this.articles.length === 0
                      ? [div().text_size(12).text_color(t.dim).child(this.refreshing ? "Loading team news..." : "No matching news yet.")]
                      : this.articles.map((article, idx) => {
                          const isRead = this.readIds.has(article.id);
                          return h_flex()
                            .id(`tl-art-${idx}`)
                            .px(8)
                            .py(6)
                            .rounded(6)
                            .justify_between()
                            .items_center()
                            .gap(10)
                            .cursor_pointer()
                            .hover((s) => s.bg(t.hover))
                            .on_click((_e, cx) => this.openArticle(article, cx))
                            .child(
                              h_flex()
                                .flex_1()
                                .min_w(0)
                                .gap(8)
                                .items_center()
                                .child(
                                  div()
                                    .id(`tl-dot-${idx}`)
                                    .text_size(11)
                                    .text_color(isRead ? t.dim : t.done)
                                    .on_click((e, cx) => {
                                      cx.stop_propagation();
                                      this.toggleRead(article.id, cx);
                                    })
                                    .child(isRead ? "○" : "●")
                                )
                                .child(
                                  div()
                                    .flex_1()
                                    .truncate()
                                    .text_size(12.5)
                                    .text_color(isRead ? t.muted : t.foreground)
                                    .child(article.title)
                                )
                            )
                            .child(
                              h_flex()
                                .gap(8)
                                .child(div().text_size(11).text_color(t.accent).child(`[${article.source}]`))
                                .child(div().text_size(11).text_color(t.dim).child(relativeAge(article.publishedUnix)))
                            );
                        })
                  )
              )
          )
      );
  }
}
```

- [ ] **Step 3: Create `scripts/install-mod.sh` and `README.md`**

`scripts/install-mod.sh`:
```bash
#!/usr/bin/env bash
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${HOME}/.config/herdr-app/mods/touchline"
mkdir -p "$(dirname "$TARGET")"
ln -sfn "$REPO_ROOT/mod" "$TARGET"
echo "Linked Touchline Herdr App mod -> $TARGET"
```

`README.md`:
```markdown
# Touchline

Track your football club in the **Premier League** and **UEFA Champions League** alongside live RSS/Atom team news — available as both a **Herdr TUI Plugin** (Rust + Ratatui) and a **Herdr App Mod** (native GPUI JS).

## Herdr TUI Plugin

```bash
# Build & link locally
cargo build --release
herdr plugin link .

# Verify actions
herdr plugin action list --plugin sustentabilitas.touchline
herdr plugin action invoke sustentabilitas.touchline.status

# Open dashboard overlay or quick popup
herdr plugin pane open --plugin sustentabilitas.touchline --entrypoint dashboard
herdr plugin pane open --plugin sustentabilitas.touchline --entrypoint quick
```

### Configuration (`$(herdr plugin config-dir sustentabilitas.touchline)/config.toml`)

```toml
team = "Arsenal"
refresh_interval_secs = 300
use_default_feeds = true

[[feeds]]
name = "Arseblog"
url = "https://arseblog.com/feed/"
filter_by_team = false
```

## Herdr App Mod

```bash
# Validate mod
herdr-app check ./mod

# Install into ~/.config/herdr-app/mods/touchline
chmod +x scripts/install-mod.sh
./scripts/install-mod.sh
```

Open the command palette in Herdr App and run **Touchline: Football Tracker**.
```

- [ ] **Step 4: Validate Herdr App mod with `herdr-app check ./mod`**

Run: `herdr-app check ./mod`
Expected: Exits with code 0 and reports no errors.

- [ ] **Step 5: Commit**

```bash
chmod +x scripts/install-mod.sh
git add mod/mod.json mod/main.js scripts/install-mod.sh README.md
git commit -m "feat(mod): add Touchline Herdr App mod, installer script, and README"
```
