# Upcoming Fixtures Per Competition Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show up to 3 upcoming fixtures per configured competition (leagues and domestic cups) for the selected club in both the Herdr TUI (Rust) and Herdr App mod (JS), via a dedicated Fixtures view and a compact panel inside each league's Full Table view.

**Architecture:** Both runtimes already fetch ESPN's `/teams/{teamId}/schedule?fixture=true` for every configured competition during matchday refresh. We preserve up to 3 upcoming fixtures per competition slug (`upcoming_by_comp` in Rust, `upcomingByComp` in JS) alongside `next_fixture`/`nextFixture` (zero extra API calls), add pure venue/opponent formatting helpers, and wire both UIs with a dedicated Fixtures view (`v` in TUI / `Fixtures` button in Herdr App) plus a compact "Next 3 Fixtures" section inside each Full Table view.

**Tech Stack:** Rust (Ratatui, Tokio, Serde, Chrono), JavaScript ES Modules (Herdr App GPUI kit, `node:test`), `cargo test`, `cargo clippy`, `herdr-app check`.

---

## File Map

| File | Responsibility |
| --- | --- |
| `src/matchday.rs` | Store `upcoming_by_comp` on `MatchdayInfo`, add `upcoming_fixtures_by_comp()` & `fixture_opponent_venue()`, populate in `fetch_matchday()`, unit tests |
| `src/app.rs` | Add `ViewMode::Fixtures`, `fixtures_scroll: u16`, `open_fixtures()`, scroll handling in `move_down()`/`move_up()`, unit tests |
| `src/main.rs` | Bind `'v'` in `handle_key()` to open `ViewMode::Fixtures`, unit test |
| `src/ui.rs` | Add `draw_fixtures()`, add `"Next 3 Fixtures"` panel to `draw_full_table()`, update `draw_footer()`, Ratatui `TestBackend` render tests |
| `mods/touchline/matchday.js` | Add `groupUpcomingByComp()` & `fixtureVenueAndOpponent()`, return `upcomingByComp` from `fetchMatchday()` |
| `mods/touchline/data.test.mjs` | Unit tests for `groupUpcomingByComp()` and `fixtureVenueAndOpponent()` |
| `mods/touchline/main.js` | Add `Fixtures` header button, `renderFixturesView()`, `"Next 3 Fixtures"` card in `renderFullTable()`, route `this.view === "fixtures"` |
| `README.md` | Document `v` keybinding in the TUI Highlights table |

---

### Task 1: Rust Data Layer (`src/matchday.rs`)

**Files:**
- Modify: `src/matchday.rs:1-150`, `src/matchday.rs:580-794`

- [ ] **Step 1: Write failing unit tests in `src/matchday.rs`**

Add `use std::collections::BTreeMap;` at the top of `src/matchday.rs`, and add these tests inside `mod tests` at the bottom of `src/matchday.rs`:

```rust
    #[test]
    fn groups_upcoming_fixtures_by_comp_sorted_filtered_and_capped_at_three() {
        let now = 1_750_000_000_i64;
        let mk = |id: &str, comp: Competition, kickoff: i64, home: &str, away: &str| UpcomingFixture {
            event_id: id.into(),
            competition: comp,
            kickoff_unix: kickoff,
            home_team: home.into(),
            away_team: away.into(),
        };

        let batches = vec![
            (
                "eng.1".to_string(),
                vec![
                    mk("old", Competition::premier_league(), now - 10_000, "Arsenal", "Old"),
                    mk("pl4", Competition::premier_league(), now + 40_000, "Arsenal", "Fourth"),
                    mk("pl2", Competition::premier_league(), now + 20_000, "Chelsea", "Arsenal"),
                    mk("pl1", Competition::premier_league(), now + 10_000, "Arsenal", "Liverpool"),
                    mk("pl3", Competition::premier_league(), now + 30_000, "Arsenal", "Everton"),
                ],
            ),
            (
                "uefa.champions".to_string(),
                vec![mk("ucl1", Competition::champions_league(), now + 15_000, "Real Madrid", "Arsenal")],
            ),
            ("eng.fa".to_string(), vec![]),
        ];

        let grouped = upcoming_fixtures_by_comp(batches, now, 3);
        assert_eq!(grouped.len(), 2);
        assert!(!grouped.contains_key("eng.fa"));

        let pl = &grouped["eng.1"];
        assert_eq!(pl.len(), 3);
        assert_eq!(
            pl.iter().map(|f| f.event_id.as_str()).collect::<Vec<_>>(),
            vec!["pl1", "pl2", "pl3"]
        );

        let ucl = &grouped["uefa.champions"];
        assert_eq!(ucl.len(), 1);
        assert_eq!(ucl[0].event_id, "ucl1");
    }

    #[test]
    fn resolves_fixture_venue_and_opponent() {
        let terms = vec!["Arsenal".to_string(), "ARS".to_string()];
        let home_fix = UpcomingFixture {
            event_id: "1".into(),
            competition: Competition::premier_league(),
            kickoff_unix: 1_750_010_000,
            home_team: "Arsenal".into(),
            away_team: "Chelsea".into(),
        };
        assert_eq!(
            fixture_opponent_venue(&home_fix, &terms),
            (Some("H"), "Chelsea".to_string())
        );

        let away_fix = UpcomingFixture {
            event_id: "2".into(),
            competition: Competition::premier_league(),
            kickoff_unix: 1_750_020_000,
            home_team: "Liverpool".into(),
            away_team: "Arsenal".into(),
        };
        assert_eq!(
            fixture_opponent_venue(&away_fix, &terms),
            (Some("A"), "Liverpool".to_string())
        );

        let neutral_fix = UpcomingFixture {
            event_id: "3".into(),
            competition: Competition::premier_league(),
            kickoff_unix: 1_750_030_000,
            home_team: "Spurs".into(),
            away_team: "Chelsea".into(),
        };
        assert_eq!(
            fixture_opponent_venue(&neutral_fix, &terms),
            (None, "Spurs vs Chelsea".to_string())
        );
    }

    #[test]
    fn matchday_info_deserializes_without_upcoming_by_comp() {
        let legacy_json = r#"{"live":null,"next_fixture":null,"recent_form":[],"lineups":null,"rival_matches":[]}"#;
        let parsed: MatchdayInfo = serde_json::from_str(legacy_json).unwrap();
        assert!(parsed.upcoming_by_comp.is_empty());
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --lib matchday::tests`
Expected: FAIL with unresolved functions `upcoming_fixtures_by_comp`, `fixture_opponent_venue`, and missing field `upcoming_by_comp`.

- [ ] **Step 3: Implement `upcoming_by_comp`, helpers, and update `fetch_matchday` in `src/matchday.rs`**

1. Add `use std::collections::BTreeMap;` at the top of `src/matchday.rs`.
2. Update `MatchdayInfo`:

```rust
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchdayInfo {
    pub live: Option<LiveMatch>,
    pub next_fixture: Option<UpcomingFixture>,
    pub upcoming_by_comp: BTreeMap<String, Vec<UpcomingFixture>>,
    pub recent_form: Vec<CompletedMatch>,
    pub lineups: Option<MatchLineups>,
    pub rival_matches: Vec<RivalMatch>,
}
```

3. Add the two pure helpers right after `format_local_kickoff`:

```rust
pub fn upcoming_fixtures_by_comp(
    batches: Vec<(String, Vec<UpcomingFixture>)>,
    now_unix: i64,
    per_comp_limit: usize,
) -> BTreeMap<String, Vec<UpcomingFixture>> {
    let mut out = BTreeMap::new();
    for (slug, fixtures) in batches {
        let mut filtered: Vec<UpcomingFixture> = fixtures
            .into_iter()
            .filter(|f| f.kickoff_unix >= now_unix - 7_200)
            .collect();
        filtered.sort_by_key(|f| f.kickoff_unix);
        filtered.truncate(per_comp_limit);
        if !filtered.is_empty() {
            out.insert(slug, filtered);
        }
    }
    out
}

pub fn fixture_opponent_venue(
    fixture: &UpcomingFixture,
    team_terms: &[String],
) -> (Option<&'static str>, String) {
    let matches_team = |name: &str| {
        let lower = name.trim().to_lowercase();
        if lower.is_empty() {
            return false;
        }
        team_terms.iter().any(|term| {
            let t = term.trim().to_lowercase();
            !t.is_empty() && (lower == t || lower.contains(&t) || t.contains(&lower))
        })
    };

    let home_match = matches_team(&fixture.home_team);
    let away_match = matches_team(&fixture.away_team);
    match (home_match, away_match) {
        (true, false) => (Some("H"), fixture.away_team.clone()),
        (false, true) => (Some("A"), fixture.home_team.clone()),
        _ => (
            None,
            format!("{} vs {}", fixture.home_team, fixture.away_team),
        ),
    }
}
```

4. In `fetch_matchday`, update `upcoming_futs` to return `(comp.slug().to_string(), fixtures)`:

```rust
    let upcoming_futs = competitions.iter().map(|comp| async move {
        let slug = comp.slug().to_string();
        if team_id.is_empty() {
            return (slug, Vec::new());
        }
        let url = schedule_url(comp, team_id, true);
        let Ok(resp) = client.get(&url).send().await else {
            return (slug, Vec::new());
        };
        let Ok(ok) = resp.error_for_status() else {
            return (slug, Vec::new());
        };
        let Ok(body) = ok.text().await else {
            return (slug, Vec::new());
        };
        (
            slug,
            parse_upcoming_schedule(comp, &body).unwrap_or_default(),
        )
    });
```

5. Replace the `next_fixture` computation in `fetch_matchday` with:

```rust
    let now = Utc::now().timestamp();
    let upcoming_by_comp = upcoming_fixtures_by_comp(upcoming_batches, now, 3);
    let next_fixture = upcoming_by_comp
        .values()
        .flatten()
        .min_by_key(|f| f.kickoff_unix)
        .cloned();
```

6. Include `upcoming_by_comp` in the returned `MatchdayInfo`:

```rust
    MatchdayInfo {
        live,
        next_fixture,
        upcoming_by_comp,
        recent_form,
        lineups,
        rival_matches,
    }
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --lib matchday::tests`
Expected: PASS (all matchday tests pass).

- [ ] **Step 5: Commit**

```bash
git add src/matchday.rs
git commit -m "feat: retain next 3 upcoming fixtures per competition in Rust matchday data"
```

---

### Task 2: Rust TUI State & Keybindings (`src/app.rs`, `src/main.rs`)

**Files:**
- Modify: `src/app.rs:45-130`, `src/app.rs:410-495`, `src/app.rs:640-725`
- Modify: `src/main.rs:540-575`, `src/main.rs:970-1010`

- [ ] **Step 1: Write failing unit tests in `src/app.rs` and `src/main.rs`**

In `src/app.rs` inside `mod tests`, add:

```rust
    #[test]
    fn fixtures_view_opens_and_scrolls() {
        let mut app = App::new(Config::default(), AppStateCache::default(), false);
        app.open_fixtures();
        assert_eq!(app.view, ViewMode::Fixtures);
        assert_eq!(app.fixtures_scroll, 0);

        app.move_down();
        app.move_down();
        assert_eq!(app.fixtures_scroll, 2);

        app.move_up();
        assert_eq!(app.fixtures_scroll, 1);

        // Opening again resets scroll to 0
        app.open_fixtures();
        assert_eq!(app.fixtures_scroll, 0);
    }
```

In `src/main.rs` inside `handle_key_navigation_and_team_picker` test, add:

```rust
        assert_eq!(handle_key(&mut app, press(KeyCode::Char('v'))), Vec::new());
        assert_eq!(app.view, ViewMode::Fixtures);
        assert_eq!(handle_key(&mut app, press(KeyCode::Esc)), Vec::new());
        assert_eq!(app.view, ViewMode::Dashboard);
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test fixtures_view_opens_and_scrolls handle_key_navigation_and_team_picker`
Expected: FAIL with missing `ViewMode::Fixtures`, `open_fixtures`, and `fixtures_scroll`.

- [ ] **Step 3: Implement `ViewMode::Fixtures`, scroll state, and `'v'` keybinding**

In `src/app.rs`:
1. Add `Fixtures` to `ViewMode`:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewMode {
    Dashboard,
    FullTable(Competition),
    Fixtures,
    Lineups,
    Stats,
    Reader,
    FeedManager,
}
```

2. Add `pub fixtures_scroll: u16,` to `App` and initialize `fixtures_scroll: 0,` in `App::new`.
3. Add `open_fixtures`:

```rust
    pub fn open_fixtures(&mut self) {
        self.view = ViewMode::Fixtures;
        self.fixtures_scroll = 0;
    }
```

4. In `App::move_down`:

```rust
            ViewMode::Fixtures => {
                self.fixtures_scroll = self.fixtures_scroll.saturating_add(1);
            }
```

5. In `App::move_up`:

```rust
            ViewMode::Fixtures => {
                self.fixtures_scroll = self.fixtures_scroll.saturating_sub(1);
            }
```

In `src/main.rs` inside `handle_key`:
Add `'v'` right after `'x'`:

```rust
        KeyCode::Char('v') => {
            app.open_fixtures();
            Vec::new()
        }
```

In `src/ui.rs`, temporarily add a `ViewMode::Fixtures => {}` arm in `draw()` if needed to compile Task 2 (or add the `draw_fixtures` stub) — wait: better to make `draw()` compile cleanly right away by calling `draw_fixtures(frame, app, chunks[1], now_unix)` in Task 3, or adding a minimal match arm here so `cargo test` compiles cleanly in Task 2! Let's add `ViewMode::Fixtures => {}` in `src/ui.rs` only if we commit Task 2 separately, OR even cleaner: keep Task 2 compiling with `ViewMode::Fixtures => {}` in `src/ui.rs` and flesh out `draw_fixtures` in Task 3.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test fixtures_view_opens_and_scrolls handle_key_navigation_and_team_picker`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/main.rs src/ui.rs
git commit -m "feat: add ViewMode::Fixtures state, scrolling, and v keybinding"
```

---

### Task 3: Rust TUI Rendering (`src/ui.rs`)

**Files:**
- Modify: `src/ui.rs:1-60`, `src/ui.rs:650-775`, `src/ui.rs:985-1015`, `src/ui.rs:1190-1256`

- [ ] **Step 1: Write failing Ratatui `TestBackend` render tests in `src/ui.rs`**

Add a test in `src/ui.rs` inside `mod tests`:

```rust
    #[test]
    fn draws_fixtures_view_and_full_table_next_three_fixtures() {
        use crate::matchday::{MatchdayInfo, UpcomingFixture};

        let now = Utc::now().timestamp();
        let pl = CompetitionTable {
            competition: Competition::premier_league(),
            rows: vec![
                sample_row(1, "Arsenal", "Arsenal", "ARS"),
                sample_row(2, "Liverpool", "Liverpool", "LIV"),
            ],
        };
        let mut tables = std::collections::BTreeMap::new();
        tables.insert("eng.1".to_string(), pl);

        let mut upcoming_by_comp = std::collections::BTreeMap::new();
        upcoming_by_comp.insert(
            "eng.1".to_string(),
            vec![
                UpcomingFixture {
                    event_id: "1".into(),
                    competition: Competition::premier_league(),
                    kickoff_unix: now + 86_400,
                    home_team: "Arsenal".into(),
                    away_team: "Chelsea".into(),
                },
                UpcomingFixture {
                    event_id: "2".into(),
                    competition: Competition::premier_league(),
                    kickoff_unix: now + 172_800,
                    home_team: "Liverpool".into(),
                    away_team: "Arsenal".into(),
                },
            ],
        );

        let cache = AppStateCache {
            tables,
            matchday: Some(MatchdayInfo {
                upcoming_by_comp,
                ..Default::default()
            }),
            ..Default::default()
        };

        let mut app = App::new(Config::default(), cache, false);
        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).expect("create test terminal");

        // Dedicated Fixtures view
        app.open_fixtures();
        terminal.draw(|f| draw(f, &app)).expect("draw fixtures");
        let fixtures_text = buffer_text(&terminal);
        assert!(fixtures_text.contains("Upcoming Fixtures"));
        assert!(fixtures_text.contains("Premier League [PL]"));
        assert!(fixtures_text.contains("(H)"));
        assert!(fixtures_text.contains("Chelsea"));
        assert!(fixtures_text.contains("(A)"));
        assert!(fixtures_text.contains("Liverpool"));
        assert!(fixtures_text.contains("No upcoming fixtures scheduled"));

        // Full Table view includes Next 3 Fixtures panel
        app.open_full_table(Competition::premier_league());
        terminal.draw(|f| draw(f, &app)).expect("draw full table");
        let table_text = buffer_text(&terminal);
        assert!(table_text.contains("Next 3 Fixtures · PL"));
        assert!(table_text.contains("Chelsea"));
        assert!(table_text.contains("Liverpool"));
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --lib ui::tests::draws_fixtures_view_and_full_table_next_three_fixtures`
Expected: FAIL (assertions fail because `draw_fixtures` is empty and `draw_full_table` doesn't render `Next 3 Fixtures`).

- [ ] **Step 3: Implement `draw_fixtures`, `fixture_line`, Full Table bottom panel, and footer hint in `src/ui.rs`**

1. Import `fixture_opponent_venue` and `UpcomingFixture` from `crate::matchday` at the top of `src/ui.rs`.
2. In `draw()`:
   - Change `ViewMode::FullTable(comp) => draw_full_table(frame, app, comp, chunks[1], now_unix),`
   - Change `ViewMode::Fixtures => draw_fixtures(frame, app, chunks[1], now_unix),`
3. Add shared line-formatting helper + `draw_fixtures`:

```rust
fn format_fixture_line(
    fixture: &UpcomingFixture,
    team_terms: &[String],
    now_unix: i64,
) -> Line<'static> {
    let (venue, opponent) = fixture_opponent_venue(fixture, team_terms);
    let when = format_local_kickoff(fixture.kickoff_unix);
    let countdown = format_countdown(fixture.kickoff_unix, now_unix);

    let mut spans: Vec<Span<'static>> = vec![Span::raw("  ")];
    if let Some(v) = venue {
        let color = if v == "H" { Color::Green } else { Color::Cyan };
        spans.push(Span::styled(
            format!("({v}) "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
    }
    spans.push(Span::styled(
        opponent,
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::styled(
        format!("  ·  {when} "),
        Style::default().fg(Color::Gray),
    ));
    spans.push(Span::styled(
        format!("({countdown})"),
        Style::default().fg(Color::Yellow),
    ));
    Line::from(spans)
}

fn draw_fixtures(frame: &mut Frame, app: &App, area: Rect, now_unix: i64) {
    let title = format!(
        " Upcoming Fixtures · {} — [j/k] Scroll · [Esc] Back ",
        app.config.team
    );
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let team_terms = app.team_terms();
    let comps = app.configured_competitions();
    let mut lines: Vec<Line<'static>> = Vec::new();

    for comp in &comps {
        lines.push(Line::from(Span::styled(
            format!("{} [{}]", comp.title(), comp.short_tag()),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )));

        let fixtures = app
            .matchday
            .as_ref()
            .and_then(|md| md.upcoming_by_comp.get(comp.slug()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        if fixtures.is_empty() {
            lines.push(Line::from(Span::styled(
                "  No upcoming fixtures scheduled",
                Style::default().fg(Color::DarkGray),
            )));
        } else {
            for f in fixtures.iter().take(3) {
                lines.push(format_fixture_line(f, &team_terms, now_unix));
            }
        }
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines).scroll((app.fixtures_scroll, 0)),
        inner,
    );
}
```

4. In `draw_full_table(frame, app, comp, area, now_unix)`:
   Split `area` vertically into `[Constraint::Min(8), Constraint::Length(6)]`:
   - Render the existing full standings table into `sections[0]`.
   - Render a compact bordered `" Next 3 Fixtures · {tag} "` panel into `sections[1]`:

```rust
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(6)])
        .split(area);
    let table_area = sections[0];
    let fixtures_area = sections[1];
```

And at the end of `draw_full_table` (and before returning early if standings are loading):

```rust
    draw_comp_fixtures_panel(frame, app, comp, fixtures_area, now_unix);
```

Where `draw_comp_fixtures_panel` is:

```rust
fn draw_comp_fixtures_panel(
    frame: &mut Frame,
    app: &App,
    comp: &Competition,
    area: Rect,
    now_unix: i64,
) {
    let block = Block::default()
        .title(format!(" Next 3 Fixtures · {} ", comp.short_tag()))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let fixtures = app
        .matchday
        .as_ref()
        .and_then(|md| md.upcoming_by_comp.get(comp.slug()))
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    if fixtures.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  No upcoming fixtures scheduled",
                Style::default().fg(Color::DarkGray),
            ))),
            inner,
        );
        return;
    }

    let team_terms = app.team_terms();
    let lines: Vec<Line<'static>> = fixtures
        .iter()
        .take(3)
        .map(|f| format_fixture_line(f, &team_terms, now_unix))
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}
```

5. Update `draw_footer` hint string to include `[v] Fixtures`:
```rust
    let hint = match app.view {
        ViewMode::Fixtures => "[Esc/0] Dashboard  [j/k] Scroll  [r] Refresh  [q] Quit",
        _ => "[1-2] Tables [3] Stats [v] Fixtures [l] Line-ups [Space] Read [u] Unread [s] Source [f] Feeds [t] Team [q]",
    };
```

- [ ] **Step 4: Run tests and clippy**

Run: `cargo test && cargo clippy --all-targets -- -D warnings`
Expected: PASS with zero warnings.

- [ ] **Step 5: Commit**

```bash
git add src/ui.rs
git commit -m "feat: add Fixtures view and Next 3 Fixtures panel in Full Table TUI"
```

---

### Task 4: Herdr App JS Data Layer (`mods/touchline/matchday.js`, `mods/touchline/data.test.mjs`)

**Files:**
- Modify: `mods/touchline/matchday.js:120-302`
- Modify: `mods/touchline/data.test.mjs:1-15`, `mods/touchline/data.test.mjs:270-295`

- [ ] **Step 1: Write failing unit tests in `mods/touchline/data.test.mjs`**

Import `groupUpcomingByComp` and `fixtureVenueAndOpponent` from `./matchday.js` at the top of `mods/touchline/data.test.mjs`, and append:

```js
test("groups upcoming fixtures by competition slug sorted, filtered, and capped at 3", () => {
  const now = 1_750_000_000;
  const mk = (eventId, competition, kickoffUnix, homeTeam, awayTeam) => ({
    eventId,
    competition,
    kickoffUnix,
    homeTeam,
    awayTeam,
  });

  const grouped = groupUpcomingByComp(
    [
      [
        "eng.1",
        [
          mk("old", "PL", now - 10_000, "Arsenal", "Old"),
          mk("pl4", "PL", now + 40_000, "Arsenal", "Fourth"),
          mk("pl2", "PL", now + 20_000, "Chelsea", "Arsenal"),
          mk("pl1", "PL", now + 10_000, "Arsenal", "Liverpool"),
          mk("pl3", "PL", now + 30_000, "Arsenal", "Everton"),
        ],
      ],
      ["uefa.champions", [mk("ucl1", "UCL", now + 15_000, "Real Madrid", "Arsenal")]],
      ["eng.fa", []],
    ],
    now,
    3
  );

  assert.deepEqual(Object.keys(grouped), ["eng.1", "uefa.champions"]);
  assert.deepEqual(
    grouped["eng.1"].map((f) => f.eventId),
    ["pl1", "pl2", "pl3"]
  );
  assert.equal(grouped["uefa.champions"].length, 1);
  assert.equal(grouped["uefa.champions"][0].eventId, "ucl1");
});

test("resolves fixture venue (H/A) and opponent with fallback", () => {
  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Arsenal", awayTeam: "Chelsea" },
      "Arsenal",
      ["Arsenal", "ARS"]
    ),
    { venue: "H", opponent: "Chelsea" }
  );
  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Liverpool", awayTeam: "Arsenal" },
      "Arsenal",
      ["Arsenal", "ARS"]
    ),
    { venue: "A", opponent: "Liverpool" }
  );
  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Spurs", awayTeam: "Chelsea" },
      "Arsenal",
      ["Arsenal", "ARS"]
    ),
    { venue: null, opponent: "Spurs vs Chelsea" }
  );
});
```

- [ ] **Step 2: Run JS tests to verify they fail**

Run: `node --test mods/touchline/data.test.mjs`
Expected: FAIL (`groupUpcomingByComp` / `fixtureVenueAndOpponent` not exported).

- [ ] **Step 3: Implement `groupUpcomingByComp`, `fixtureVenueAndOpponent`, and update `fetchMatchday` in `mods/touchline/matchday.js`**

Add the two exported helpers right after `parseUpcomingSchedule`:

```js
export function groupUpcomingByComp(batchesBySlug, nowUnix = Math.floor(Date.now() / 1000), perCompLimit = 3) {
  const out = {};
  for (const [slug, fixtures] of batchesBySlug ?? []) {
    const filtered = (fixtures ?? [])
      .filter((f) => f.kickoffUnix >= nowUnix - 7200)
      .sort((a, b) => a.kickoffUnix - b.kickoffUnix)
      .slice(0, perCompLimit);
    if (filtered.length > 0) {
      out[slug] = filtered;
    }
  }
  return out;
}

export function fixtureVenueAndOpponent(fixture, teamName, teamTerms = []) {
  const terms = [teamName, ...(teamTerms ?? [])]
    .map((t) => String(t ?? "").trim().toLowerCase())
    .filter(Boolean);
  const matches = (name) => {
    const lower = String(name ?? "").trim().toLowerCase();
    if (!lower) return false;
    return terms.some((t) => lower === t || lower.includes(t) || t.includes(lower));
  };
  const isHome = matches(fixture?.homeTeam);
  const isAway = matches(fixture?.awayTeam);
  if (isHome && !isAway) return { venue: "H", opponent: fixture.awayTeam };
  if (isAway && !isHome) return { venue: "A", opponent: fixture.homeTeam };
  return { venue: null, opponent: `${fixture?.homeTeam ?? ""} vs ${fixture?.awayTeam ?? ""}` };
}
```

Update `fetchMatchday` in `mods/touchline/matchday.js`:
1. Return `[slug, parsed]` from `upcomingBatches`:

```js
    Promise.all(
      comps.map(async (slug) => {
        if (!teamId) return [slug, []];
        const j = await safeJson(scheduleUrl(slug, teamId, true));
        return [slug, j ? parseUpcomingSchedule(compTag(slug), j) : []];
      })
    ),
```

2. Build `upcomingByComp` and derive `nextFixture`:

```js
  const now = Math.floor(Date.now() / 1000);
  const upcomingByComp = groupUpcomingByComp(upcomingBatches, now, 3);
  const nextFixture =
    Object.values(upcomingByComp)
      .flat()
      .sort((a, b) => a.kickoffUnix - b.kickoffUnix)[0] ?? null;
```

3. Return `upcomingByComp` from `fetchMatchday`:

```js
  return { live, nextFixture, upcomingByComp, recentForm, lineups, rivalMatches };
```

- [ ] **Step 4: Run JS tests to verify they pass**

Run: `node --test mods/touchline/data.test.mjs`
Expected: PASS (all tests pass).

- [ ] **Step 5: Commit**

```bash
git add mods/touchline/matchday.js mods/touchline/data.test.mjs
git commit -m "feat: retain next 3 upcoming fixtures per competition in Herdr App mod"
```

---

### Task 5: Herdr App JS UI (`mods/touchline/main.js`), README & Full Verification

**Files:**
- Modify: `mods/touchline/main.js:25-35`, `mods/touchline/main.js:555-580`, `mods/touchline/main.js:1505-1687`
- Modify: `README.md:20-40`

- [ ] **Step 1: Import `fixtureVenueAndOpponent` and add team-terms helper in `mods/touchline/main.js`**

Update import from `./matchday.js`:

```js
import { formatCountdown, formatKickoff, fixtureVenueAndOpponent } from "./matchday.js";
```

Add a small helper method on `Touchline` class to get the club's name variants from cached standings:

```js
  teamTerms() {
    const terms = [this.config.team];
    for (const table of Object.values(this.cache?.tables ?? {})) {
      const idx = findTeamIndex(table, this.config.team);
      if (idx !== -1) {
        const row = table.rows[idx];
        if (row.shortName) terms.push(row.shortName);
        if (row.name) terms.push(row.name);
      }
    }
    return terms;
  }
```

- [ ] **Step 2: Add `Fixtures` button in `renderHeader`, `renderFixtureRows`, `renderFixturesView`, and integrate into `renderFullTable` & `render()`**

1. In `renderHeader(t)`, add a `Fixtures` button next to `Stats`:

```js
      .child(
        this.renderButton(
          "tl-fixtures-btn",
          "Fixtures",
          t,
          (_e, cx) => {
            this.view = "fixtures";
            cx.notify();
          },
          this.view === "fixtures"
        )
      )
```

2. Add `renderFixtureList(idPrefix, fixtures, t)` helper method on `Touchline`:

```js
  renderFixtureList(idPrefix, fixtures, t) {
    if (!fixtures || fixtures.length === 0) {
      return [
        div()
          .text_size(11.5)
          .text_color(t.dim)
          .child("No upcoming fixtures scheduled"),
      ];
    }
    const terms = this.teamTerms();
    return fixtures.slice(0, 3).map((f, idx) => {
      const { venue, opponent } = fixtureVenueAndOpponent(f, this.config.team, terms);
      const when = formatKickoff(f.kickoffUnix);
      const countdown = formatCountdown(f.kickoffUnix);
      return h_flex()
        .id(`${idPrefix}-${idx}`)
        .w_full()
        .gap(8)
        .py(3)
        .items_center()
        .text_size(11.5)
        .when(Boolean(venue), (el) =>
          el.child(
            div()
              .w(28)
              .text_size(11)
              .font_semibold()
              .text_color(venue === "H" ? t.done : t.accent)
              .child(`(${venue})`)
          )
        )
        .child(
          div()
            .flex_1()
            .min_w(0)
            .font_medium()
            .text_color(t.foreground)
            .child(opponent)
        )
        .child(div().text_size(11).text_color(t.dim).child(when))
        .child(
          div()
            .w(54)
            .text_size(11)
            .font_medium()
            .text_color(t.working)
            .child(countdown)
        );
    });
  }
```

3. Add `renderFixturesView(t)`:

```js
  renderFixturesView(t) {
    const comps = this.config.competitions ?? DEFAULT_COMPETITIONS;
    const byComp = this.cache?.matchday?.upcomingByComp ?? {};

    let list = v_flex()
      .id("tl-fixtures-scroll")
      .flex_1()
      .min_h(0)
      .w_full()
      .overflow_y_scrollbar()
      .track_scroll(this.scroll)
      .gap(10);

    for (const slug of comps) {
      const meta = competitionMeta(slug);
      const fixtures = byComp[slug] ?? [];
      list = list.child(
        v_flex()
          .id(`tl-fix-card-${slug}`)
          .w_full()
          .p(10)
          .gap(6)
          .rounded(8)
          .border_1()
          .border_color(t.border)
          .bg(t.surface)
          .child(
            h_flex()
              .w_full()
              .items_center()
              .gap(8)
              .child(
                div()
                  .flex_1()
                  .text_size(12.5)
                  .font_semibold()
                  .text_color(t.foreground)
                  .child(`${meta.title} [${meta.tag}]`)
              )
              .child(
                div()
                  .text_size(10.5)
                  .text_color(t.dim)
                  .child(fixtures.length ? `Next ${Math.min(3, fixtures.length)}` : "None")
              )
          )
          .children(this.renderFixtureList(`tl-fix-${slug}`, fixtures, t))
      );
    }

    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(10)
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .items_center()
          .child(
            this.renderButton("tl-back-fixtures", "← Back to Dashboard", t, (_e, cx) => {
              this.view = "dashboard";
              cx.notify();
            })
          )
          .child(
            div()
              .flex_1()
              .text_size(13)
              .font_semibold()
              .text_color(t.foreground)
              .child(`${this.config.team} · Upcoming Fixtures`)
          )
      )
      .child(list);
  }
```

4. Update `renderFullTable(slug, comp, title, table, t)` (pass `slug` from `render()`):
   Insert a compact `"Next 3 Fixtures"` card directly below the top bar and above the standings table:

```js
      .child(
        v_flex()
          .id(`tl-table-fixtures-${slug}`)
          .w_full()
          .p(10)
          .gap(4)
          .rounded(8)
          .border_1()
          .border_color(t.border)
          .bg(t.surface)
          .child(
            div()
              .text_size(11.5)
              .font_semibold()
              .text_color(t.dim)
              .child(`NEXT 3 FIXTURES · ${comp}`)
          )
          .children(
            this.renderFixtureList(
              `tl-tbl-fix-${slug}`,
              this.cache?.matchday?.upcomingByComp?.[slug] ?? [],
              t
            )
          )
      )
```

5. In `render()`, pass `slug` to `renderFullTable` and route `this.view === "fixtures"`:

```js
    if (this.view.startsWith("table:")) {
      const slug = this.view.slice("table:".length);
      const meta = competitionMeta(slug);
      root = root.child(
        this.renderFullTable(slug, meta.tag, `${meta.title} Standings`, this.cache?.tables?.[slug], t)
      );
    } else if (this.view === "fixtures") {
      root = root.child(this.renderFixturesView(t));
    } else if (this.view === "lineups") {
```

- [ ] **Step 3: Update `README.md` keybinding table**

Add a row to the TUI Highlights table in `README.md`:
`| \`v\` | Open **Upcoming Fixtures** (next 3 fixtures per configured league/cup) |`

- [ ] **Step 4: Run full verification suite**

Run:
```bash
cargo test
cargo clippy --all-targets -- -D warnings
node --test mods/touchline/data.test.mjs
herdr-app check ./mods/touchline
```
Expected: All Rust tests pass, Clippy passes with `-D warnings`, all JS tests pass, and `herdr-app check ./mods/touchline` reports OK.

- [ ] **Step 5: Commit**

```bash
git add mods/touchline/main.js README.md
git commit -m "feat: add Fixtures view and Next 3 Fixtures panel in Herdr App mod"
```
