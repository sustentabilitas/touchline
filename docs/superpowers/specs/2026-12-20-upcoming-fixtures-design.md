# Upcoming Fixtures Per Competition — Design Spec

**Date:** 2026-12-20
**Status:** Draft for review

## Summary

Add the ability to view the next 3 upcoming fixtures per configured competition (leagues and domestic cups) for the selected club across both the **Herdr TUI plugin** (Rust) and the **Herdr App mod** (JS).

Because both runtimes already fetch ESPN's `/teams/{teamId}/schedule?fixture=true` endpoint for every configured competition during matchday refresh, this feature requires **zero additional network requests**.

---

## Scope

- **Surfaces:** Both Herdr TUI (`src/`) and Herdr App mod (`mods/touchline/`).
- **Competitions:** All configured competitions (leagues and domestic cups, e.g. Premier League, UEFA Champions League, FA Cup, Carabao Cup).
- **Presentation:**
  1. A dedicated **Upcoming Fixtures** view grouped by competition (`v` in TUI, `Fixtures` button in Herdr App).
  2. A compact **"Next 3 Fixtures"** section inside each competition's **Full Table** view.
- **Out of scope:** Changing the main dashboard layout, changing the CLI `status` output format, or adding new ESPN API endpoints.

---

## Architecture & Data Flow

### 1. Rust Data Layer (`src/matchday.rs`)

- Add `upcoming_by_comp: BTreeMap<String, Vec<UpcomingFixture>>` to `MatchdayInfo`:
  - Keyed by competition slug (`comp.slug().to_string()`, e.g. `"eng.1"`, `"uefa.champions"`, `"eng.fa"`).
  - Annotated with `#[serde(default)]` (already covered by `#[serde(default)]` on `MatchdayInfo`) so existing cached `state.json` snapshots without this field deserialize cleanly to an empty map.
- Add a pure, unit-testable helper:
  ```rust
  pub fn upcoming_fixtures_by_comp(
      batches: Vec<(String, Vec<UpcomingFixture>)>,
      now_unix: i64,
      per_comp_limit: usize,
  ) -> BTreeMap<String, Vec<UpcomingFixture>>
  ```
  - For each `(slug, fixtures)` batch:
    - Filter to `kickoff_unix >= now_unix - 7200` (matching the existing `next_fixture` cutoff).
    - Sort ascending by `kickoff_unix`.
    - Truncate to `per_comp_limit` (`3`).
    - Omit empty competitions from the map; UI iterates over configured competitions and renders `"No upcoming fixtures scheduled"` when a slug is absent or empty.
- In `fetch_matchday`:
  - Have `upcoming_futs` return `(comp.slug().to_string(), fixtures)` instead of discarding the competition slug.
  - Populate `upcoming_by_comp = upcoming_fixtures_by_comp(upcoming_batches, now_unix, 3)`.
  - Compute `next_fixture` as the earliest fixture across all values of `upcoming_by_comp` (identical behavior to today).
- Add a small pure formatting helper for home/away + opponent display:
  ```rust
  pub fn fixture_opponent_venue(fixture: &UpcomingFixture, team_terms: &[String]) -> (Option<&'static str>, String)
  ```
  - Matches `fixture.home_team` or `fixture.away_team` (case-insensitive exact or substring match against `team_terms` — the club's configured name, short name, and full name from standings).
  - Returns `(Some("H"), fixture.away_team.clone())` if the club is home, `(Some("A"), fixture.home_team.clone())` if away, or `(None, format!("{} vs {}", fixture.home_team, fixture.away_team))` if neither matches cleanly.

### 2. Herdr App JS Data Layer (`mods/touchline/matchday.js`)

- Add a pure, unit-testable helper:
  ```js
  export function groupUpcomingByComp(batchesBySlug, nowUnix, perCompLimit = 3)
  ```
  - Takes an array of `[slug, UpcomingFixture[]]` entries.
  - For each `[slug, fixtures]`: filters `f.kickoffUnix >= nowUnix - 7200`, sorts ascending by `kickoffUnix`, slices to `perCompLimit` (`3`), and stores under `result[slug]`.
- Add a pure venue/opponent helper:
  ```js
  export function fixtureVenueAndOpponent(fixture, teamName, teamTerms = [])
  ```
  - Mirrors the Rust helper: returns `{ venue: "H" | "A" | null, opponent: string }`.
- In `fetchMatchday`:
  - Have `upcomingBatches` return `[slug, parseUpcomingSchedule(compTag(slug), j)]`.
  - Compute `upcomingByComp = groupUpcomingByComp(upcomingBatches, now, 3)`.
  - Derive `nextFixture` from the earliest fixture across `Object.values(upcomingByComp).flat()`.
  - Return `{ live, nextFixture, upcomingByComp, recentForm, lineups, rivalMatches }`.

---

## UI Design

### 3. Herdr TUI (`src/app.rs`, `src/main.rs`, `src/ui.rs`)

- **State & Navigation (`src/app.rs`, `src/main.rs`):**
  - Add `ViewMode::Fixtures` to `ViewMode`.
  - Add `pub fixtures_scroll: u16` to `App` (initialized to `0`, reset to `0` when opening `ViewMode::Fixtures`).
  - Bind key `'v'` (in `src/main.rs` normal key handler) to switch to `ViewMode::Fixtures` and reset `fixtures_scroll = 0`.
  - `Esc` / `'0'` returns to `ViewMode::Dashboard` (existing behavior).
  - `j` / `Down` increments `fixtures_scroll` and `k` / `Up` decrements `fixtures_scroll` when `app.view == ViewMode::Fixtures`.
  - Update `draw_footer` in `src/ui.rs` to show `[v] Fixtures` in the dashboard hint bar and `[Esc/0] Dashboard  [j/k] Scroll  [r] Refresh  [q] Quit` in the Fixtures view.
- **Dedicated Fixtures View (`draw_fixtures` in `src/ui.rs`):**
  - Outer bordered block titled `" Upcoming Fixtures · {team} "`.
  - Iterates over `app.configured_competitions()` (leagues + domestic cups, in configured order).
  - For each competition:
    - Section header line: bold cyan `{comp.title()} [{comp.short_tag()}]`.
    - Look up fixtures via `app.matchday.as_ref().and_then(|m| m.upcoming_by_comp.get(comp.slug()))`.
    - If empty/missing: render indented dim line `"  No upcoming fixtures scheduled"`.
    - Otherwise, for each of up to 3 fixtures:
      - Venue badge: `(H)` in green bold, `(A)` in cyan bold (or omitted if ambiguous).
      - Opponent name in white bold (or `Home vs Away`).
      - Kickoff date/time (`format_local_kickoff(f.kickoff_unix)`) in gray.
      - Relative countdown (`format_countdown(f.kickoff_unix, now_unix)`) in yellow/dark gray.
    - Blank spacer line between competitions.
  - Rendered with `Paragraph::new(lines).scroll((app.fixtures_scroll, 0))`.
- **Full Table View (`draw_full_table` in `src/ui.rs`):**
  - Split the content area vertically into:
    - Top: `Constraint::Min(8)` — existing full standings table.
    - Bottom: `Constraint::Length(6)` — bordered panel titled `" Next 3 Fixtures · {comp.short_tag()} "`.
  - Inside the bottom panel, render up to 3 upcoming fixtures for `comp.slug()` using the same row format, or `"No upcoming fixtures scheduled"` in dim text when none are available.

### 4. Herdr App Mod (`mods/touchline/main.js`)

- **Header Button:**
  - Add a `Fixtures` button in the top action bar (alongside `Stats` and `Line-ups`), highlighted when `this.view === "fixtures"`, setting `this.view = "fixtures"` on click.
- **Dedicated Fixtures View (`renderFixturesView`):**
  - Top bar: `← Back to Dashboard` button + title `{team} · Upcoming Fixtures`.
  - Scrollable vertical container listing one card per configured competition (`this.config.competitions ?? DEFAULT_COMPETITIONS`), using `competitionMeta(slug)` for the title and short tag.
  - Each card renders up to 3 fixture rows (`(H)` / `(A)` pill, opponent name, `formatKickoff(f.kickoffUnix)`, `formatCountdown(f.kickoffUnix)`), or `"No upcoming fixtures scheduled"` in dim text.
- **Full Table View (`renderFullTable`):**
  - Add a compact `"Next 3 Fixtures"` card directly below the view header (above the scrollable standings table) showing up to 3 upcoming fixtures for that league's slug, or `"No upcoming fixtures scheduled"`.

---

## Error Handling & Edge Cases

- **Partial ESPN failures:** If one competition's schedule request fails or returns non-200, `upcoming_futs` / `safeJson` returns an empty list for that competition; other competitions still populate normally.
- **Unresolved `team_id`:** When `team_id` is empty (e.g., team not found in any standings table), `upcoming_by_comp` is empty and all competitions display `"No upcoming fixtures scheduled"`.
- **Backwards-compatible cache:** Old `state.json` (Rust) and `localStorage` `touchline:cache` (JS) without `upcoming_by_comp` / `upcomingByComp` default cleanly to empty maps/objects until the next refresh.
- **Club name matching for `(H)`/`(A)`:** Uses `app.team_terms()` (Rust) and club name/shortName terms from standings (JS) so clubs with differing full vs. short names (e.g. `"Manchester United"` vs `"Man United"`, `"Tottenham Hotspur"` vs `"Tottenham"`) still get accurate `(H)`/`(A)` badges, falling back cleanly to `Home vs Away` if unmatched.

---

## Testing & Verification

1. **Rust unit tests:**
   - `src/matchday.rs`:
     - `upcoming_fixtures_by_comp` caps each competition at 3, sorts chronologically per competition, filters out matches older than `now - 7200`, and keeps multiple competitions separate.
     - `fixture_opponent_venue` detects Home, Away, and fallback cases.
     - `MatchdayInfo` serde round-trip and backwards-compatible deserialization when `upcoming_by_comp` is absent.
   - `src/app.rs`:
     - `ViewMode::Fixtures` scrolling (`move_down` / `move_up`) and state transitions.
2. **JS unit tests (`mods/touchline/data.test.mjs`):**
   - `groupUpcomingByComp` caps at 3 per slug, sorts ascending, filters past matches.
   - `fixtureVenueAndOpponent` handles Home, Away, and unmatched fallback.
3. **Full verification:**
   - `cargo test`
   - `cargo clippy --all-targets -- -D warnings`
   - `node --test mods/touchline/data.test.mjs`
   - `herdr-app check ./mods/touchline`
