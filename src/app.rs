use std::collections::{BTreeMap, HashSet};
use tap::{Pipe, Tap};

use crate::config::Config;
use crate::logo::LogoCells;
use crate::matchday::MatchdayInfo;
use crate::news::NewsArticle;
use crate::standings::{Competition, CompetitionTable};
use crate::state::AppStateCache;
use crate::stats::ClubStats;

const FALLBACK_TEAMS: &[&str] = &[
    "AC Milan",
    "Arsenal",
    "Aston Villa",
    "Atletico Madrid",
    "Barcelona",
    "Bayer Leverkusen",
    "Bayern Munich",
    "Benfica",
    "Borussia Dortmund",
    "Bournemouth",
    "Brentford",
    "Brighton & Hove Albion",
    "Celtic",
    "Chelsea",
    "Crystal Palace",
    "Everton",
    "Fulham",
    "Inter Milan",
    "Juventus",
    "Liverpool",
    "Manchester City",
    "Manchester United",
    "Newcastle United",
    "Nottingham Forest",
    "Paris Saint-Germain",
    "PSV Eindhoven",
    "Real Madrid",
    "Sporting CP",
    "Tottenham Hotspur",
    "West Ham United",
    "Wolverhampton Wanderers",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewMode {
    Dashboard,
    FullTable(Competition),
    Lineups,
    Stats,
    Fixtures,
    Reader,
    FeedManager,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppAction {
    None,
    Quit,
    Refresh,
    OpenUrl(String),
    FetchReader {
        article_id: String,
        url: String,
        fallback_summary: String,
    },
    SaveConfig,
    SaveState,
}

#[derive(Debug, Clone)]
pub struct App {
    pub config: Config,
    pub tables: BTreeMap<String, CompetitionTable>,
    pub matchday: Option<MatchdayInfo>,
    pub stats: Option<ClubStats>,
    pub logo: Option<LogoCells>,
    pub articles: Vec<NewsArticle>,
    pub read_ids: HashSet<String>,
    pub last_updated_unix: Option<i64>,
    pub view: ViewMode,
    pub news_selected: usize,
    pub table_selected: usize,
    pub unread_only: bool,
    pub source_filter: Option<String>,
    pub reader_article: Option<NewsArticle>,
    pub reader_paragraphs: Vec<String>,
    pub reader_loading: bool,
    pub reader_scroll: u16,
    pub fixtures_scroll: u16,
    pub feed_selected: usize,
    pub refreshing: bool,
    pub warnings: Vec<String>,
    pub team_picker_open: bool,
    pub team_query: String,
    pub team_picker_selected: usize,
    pub dont_show_picker_again: bool,
}

impl App {
    pub fn new(config: Config, cache: AppStateCache, open_picker_on_start: bool) -> Self {
        let dont_show_picker_again = !config.prompt_team_on_start;
        Self {
            config,
            tables: cache.tables,
            matchday: cache.matchday,
            stats: cache.stats,
            logo: None,
            articles: cache.articles,
            read_ids: cache.read_article_ids,
            last_updated_unix: cache.last_updated_unix,
            view: ViewMode::Dashboard,
            news_selected: 0,
            table_selected: 0,
            unread_only: false,
            source_filter: None,
            reader_article: None,
            reader_paragraphs: Vec::new(),
            reader_loading: false,
            reader_scroll: 0,
            fixtures_scroll: 0,
            feed_selected: 0,
            refreshing: false,
            warnings: Vec::new(),
            team_picker_open: open_picker_on_start,
            team_query: String::new(),
            team_picker_selected: 0,
            dont_show_picker_again,
        }
    }

    pub fn to_state_cache(&self) -> AppStateCache {
        AppStateCache {
            tables: self.tables.clone(),
            matchday: self.matchday.clone(),
            stats: self.stats.clone(),
            articles: self.articles.clone(),
            last_updated_unix: self.last_updated_unix,
            read_article_ids: self.read_ids.clone(),
        }
    }

    pub fn unread_count(&self) -> usize {
        self.articles
            .iter()
            .filter(|article| !self.read_ids.contains(&article.id))
            .count()
    }

    pub fn is_read(&self, id: &str) -> bool {
        self.read_ids.contains(id)
    }

    pub fn is_muted(&self, article: &NewsArticle) -> bool {
        if self.config.mute_keywords.is_empty() {
            return false;
        }
        let hay = format!(
            "{} {}",
            article.title.to_lowercase(),
            article.summary.to_lowercase()
        );
        self.config
            .mute_keywords
            .iter()
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .any(|k| hay.contains(&k))
    }

    pub fn is_highlighted(&self, article: &NewsArticle) -> bool {
        if self.config.highlight_keywords.is_empty() {
            return false;
        }
        let hay = format!(
            "{} {}",
            article.title.to_lowercase(),
            article.summary.to_lowercase()
        );
        self.config
            .highlight_keywords
            .iter()
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .any(|k| hay.contains(&k))
    }

    pub fn available_sources(&self) -> Vec<String> {
        let mut set = std::collections::BTreeSet::new();
        for a in &self.articles {
            if !self.is_muted(a) && !a.source.trim().is_empty() {
                set.insert(a.source.clone());
            }
        }
        set.into_iter().collect()
    }

    pub fn visible_articles(&self) -> Vec<&NewsArticle> {
        self.articles
            .iter()
            .filter(|a| !self.is_muted(a))
            .filter(|a| !self.unread_only || !self.read_ids.contains(&a.id))
            .filter(|a| {
                self.source_filter
                    .as_deref()
                    .map(|src| a.source.eq_ignore_ascii_case(src))
                    .unwrap_or(true)
            })
            .collect()
    }

    pub fn selected_article(&self) -> Option<&NewsArticle> {
        self.visible_articles().get(self.news_selected).copied()
    }

    pub fn toggle_unread_only(&mut self) {
        self.unread_only = !self.unread_only;
        let len = self.visible_articles().len();
        self.news_selected = if len == 0 { 0 } else { self.news_selected.min(len - 1) };
    }

    pub fn cycle_source_filter(&mut self) {
        let sources = self.available_sources();
        if sources.is_empty() {
            self.source_filter = None;
            return;
        }
        self.source_filter = match self.source_filter.as_deref() {
            None => sources.first().cloned(),
            Some(curr) => sources
                .iter()
                .position(|s| s.eq_ignore_ascii_case(curr))
                .and_then(|idx| sources.get(idx + 1).cloned()),
        };
        let len = self.visible_articles().len();
        self.news_selected = if len == 0 { 0 } else { self.news_selected.min(len - 1) };
    }

    pub fn open_reader_for_selected(&mut self) -> Vec<AppAction> {
        let Some(article) = self.selected_article().cloned() else {
            return Vec::new();
        };
        let id = article.id.clone();
        let url = article.url.clone();
        let fallback_summary = article.summary.clone();
        self.read_ids.insert(id.clone());
        self.reader_article = Some(article);
        self.reader_paragraphs = if fallback_summary.trim().is_empty() {
            Vec::new()
        } else {
            vec![fallback_summary.clone()]
        };
        self.reader_loading = !url.trim().is_empty();
        self.reader_scroll = 0;
        self.view = ViewMode::Reader;

        let mut actions = vec![AppAction::SaveState];
        if !url.trim().is_empty() {
            actions.push(AppAction::FetchReader {
                article_id: id,
                url,
                fallback_summary,
            });
        }
        actions
    }

    pub fn toggle_default_feeds(&mut self) -> Vec<AppAction> {
        self.config.use_default_feeds = !self.config.use_default_feeds;
        vec![AppAction::SaveConfig, AppAction::Refresh]
    }

    pub fn remove_selected_custom_feed(&mut self) -> Vec<AppAction> {
        if self.feed_selected == 0 {
            return Vec::new();
        }
        let custom_idx = self.feed_selected - 1;
        if custom_idx < self.config.feeds.len() {
            self.config.feeds.remove(custom_idx);
            let max_row = self.config.feeds.len();
            self.feed_selected = self.feed_selected.min(max_row);
            return vec![AppAction::SaveConfig, AppAction::Refresh];
        }
        Vec::new()
    }

    pub fn configured_competitions(&self) -> Vec<Competition> {
        let comps: Vec<Competition> = self
            .config
            .competitions
            .iter()
            .map(Competition::new)
            .filter(|c| !c.slug().is_empty())
            .collect();
        if comps.is_empty() {
            vec![
                Competition::premier_league(),
                Competition::champions_league(),
            ]
        } else {
            comps
        }
    }

    pub fn table_competitions(&self) -> Vec<Competition> {
        self.configured_competitions()
            .into_iter()
            .filter(|c| c.has_standings())
            .collect()
    }

    pub fn table_for(&self, comp: &Competition) -> Option<&CompetitionTable> {
        self.tables.get(comp.slug())
    }

    pub fn is_rival_team(&self, row: &crate::standings::TeamRow) -> bool {
        self.config
            .rivals
            .iter()
            .take(2)
            .map(|r| r.trim().to_lowercase())
            .filter(|r| !r.is_empty())
            .any(|needle| {
                let name = row.name.to_lowercase();
                let short = row.short_name.to_lowercase();
                let abbr = row.abbreviation.to_lowercase();
                name == needle
                    || short == needle
                    || abbr == needle
                    || name.contains(&needle)
                    || (!short.is_empty() && needle.contains(&short))
            })
    }

    pub fn active_table(&self) -> Option<&CompetitionTable> {
        match &self.view {
            ViewMode::FullTable(comp) => self.tables.get(comp.slug()),
            ViewMode::Dashboard
            | ViewMode::Lineups
            | ViewMode::Stats
            | ViewMode::Fixtures
            | ViewMode::Reader
            | ViewMode::FeedManager => None,
        }
    }

    pub fn resolved_team_id(&self) -> String {
        self.configured_competitions()
            .iter()
            .filter_map(|c| self.tables.get(c.slug()))
            .find_map(|table| {
                table
                    .find_team(&self.config.team)
                    .map(|row| row.team_id.clone())
                    .filter(|id| !id.is_empty())
            })
            .unwrap_or_default()
    }

    pub fn resolved_logo_url(&self) -> String {
        self.configured_competitions()
            .iter()
            .filter_map(|c| self.tables.get(c.slug()))
            .find_map(|table| {
                table
                    .find_team(&self.config.team)
                    .map(|row| row.logo_url.clone())
                    .filter(|url| !url.is_empty())
            })
            .unwrap_or_default()
    }

    pub fn team_terms(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        std::iter::once(self.config.team.as_str())
            .chain(
                self.tables
                    .values()
                    .filter_map(|table| table.find_team(&self.config.team))
                    .flat_map(|row| [row.short_name.as_str(), row.name.as_str()]),
            )
            .map(str::trim)
            .filter(|term| !term.is_empty() && seen.insert(term.to_lowercase()))
            .map(str::to_string)
            .collect()
    }

    pub fn filtered_picker_teams(&self) -> Vec<String> {
        let needle = self.team_query.trim().to_lowercase();

        self.tables
            .values()
            .flat_map(|table| table.rows.iter().map(|row| row.name.trim()))
            .filter(|name| !name.is_empty())
            .fold(BTreeMap::<String, String>::new(), |mut acc, name| {
                acc.entry(name.to_lowercase())
                    .or_insert_with(|| name.to_string());
                acc
            })
            .pipe(|names| {
                if names.is_empty() {
                    FALLBACK_TEAMS
                        .iter()
                        .map(|&name| (name.to_lowercase(), name.to_string()))
                        .collect()
                } else {
                    names
                }
            })
            .into_values()
            .filter(|name| needle.is_empty() || name.to_lowercase().contains(&needle))
            .collect::<Vec<_>>()
            .tap_mut(|teams| teams.sort_by_key(|name| name.to_lowercase()))
    }

    pub fn move_down(&mut self) {
        if self.team_picker_open {
            let len = self.filtered_picker_teams().len();
            if len > 0 {
                self.team_picker_selected = (self.team_picker_selected + 1).min(len - 1);
            }
            return;
        }

        match self.view {
            ViewMode::Dashboard => {
                let len = self.visible_articles().len();
                if len > 0 {
                    self.news_selected = (self.news_selected + 1).min(len - 1);
                }
            }
            ViewMode::FullTable(_) => {
                let len = self.active_table().map(|t| t.rows.len()).unwrap_or(0);
                if len > 0 {
                    self.table_selected = (self.table_selected + 1).min(len - 1);
                }
            }
            ViewMode::Reader => {
                self.reader_scroll = self.reader_scroll.saturating_add(1);
            }
            ViewMode::Fixtures => {
                self.fixtures_scroll = self.fixtures_scroll.saturating_add(1);
            }
            ViewMode::FeedManager => {
                let max_row = self.config.feeds.len();
                self.feed_selected = (self.feed_selected + 1).min(max_row);
            }
            ViewMode::Lineups | ViewMode::Stats => {}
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
            ViewMode::Reader => {
                self.reader_scroll = self.reader_scroll.saturating_sub(1);
            }
            ViewMode::Fixtures => {
                self.fixtures_scroll = self.fixtures_scroll.saturating_sub(1);
            }
            ViewMode::FeedManager => {
                self.feed_selected = self.feed_selected.saturating_sub(1);
            }
            ViewMode::Lineups | ViewMode::Stats => {}
        }
    }

    pub fn open_fixtures(&mut self) {
        self.view = ViewMode::Fixtures;
        self.fixtures_scroll = 0;
    }

    pub fn open_full_table(&mut self, comp: Competition) {
        self.view = ViewMode::FullTable(comp);
        self.table_selected = self
            .active_table()
            .and_then(|table| table.find_team_index(&self.config.team))
            .unwrap_or(0);
    }

    pub fn toggle_selected_read(&mut self) -> AppAction {
        let Some(article) = self.selected_article() else {
            return AppAction::None;
        };

        let id = article.id.clone();
        if !self.read_ids.remove(&id) {
            self.read_ids.insert(id);
        }
        AppAction::SaveState
    }

    pub fn mark_all_read(&mut self) -> AppAction {
        let mut changed = false;
        for article in &self.articles {
            if self.read_ids.insert(article.id.clone()) {
                changed = true;
            }
        }

        if changed {
            AppAction::SaveState
        } else {
            AppAction::None
        }
    }

    pub fn open_selected_article(&mut self) -> AppAction {
        let Some(article) = self.selected_article() else {
            return AppAction::None;
        };

        let id = article.id.clone();
        let url = article.url.trim().to_string();
        self.read_ids.insert(id);

        if !url.is_empty() {
            AppAction::OpenUrl(url)
        } else {
            AppAction::SaveState
        }
    }

    pub fn toggle_dont_show_picker_again(&mut self) {
        self.dont_show_picker_again = !self.dont_show_picker_again;
    }

    pub fn cancel_team_picker(&mut self) -> Vec<AppAction> {
        self.team_picker_open = false;
        self.team_query.clear();
        self.team_picker_selected = 0;
        let next_prompt = !self.dont_show_picker_again;
        if self.config.prompt_team_on_start != next_prompt || self.dont_show_picker_again {
            self.config.prompt_team_on_start = next_prompt;
            return vec![AppAction::SaveConfig];
        }
        Vec::new()
    }

    pub fn confirm_team_picker(&mut self) -> Vec<AppAction> {
        let candidates = self.filtered_picker_teams();
        let chosen = if !candidates.is_empty() {
            let idx = self.team_picker_selected.min(candidates.len() - 1);
            Some(candidates[idx].clone())
        } else {
            let trimmed = self.team_query.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        };

        self.team_picker_open = false;
        self.team_query.clear();
        self.team_picker_selected = 0;
        self.config.prompt_team_on_start = !self.dont_show_picker_again;

        if let Some(new_team) = chosen {
            if !new_team.eq_ignore_ascii_case(&self.config.team) {
                self.config.team = new_team;
                self.news_selected = 0;
                return vec![AppAction::SaveConfig, AppAction::Refresh];
            }
        }

        vec![AppAction::SaveConfig]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standings::TeamRow;

    fn sample_article(id: &str, url: &str) -> NewsArticle {
        NewsArticle {
            id: id.to_string(),
            title: format!("Headline {id}"),
            url: url.to_string(),
            source: "BBC Sport".to_string(),
            summary: "Summary".to_string(),
            published_unix: Some(1_735_000_000),
        }
    }

    fn sample_row(rank: u32, name: &str, short_name: &str, abbr: &str) -> TeamRow {
        TeamRow {
            team_id: rank.to_string(),
            logo_url: String::new(),
            rank,
            name: name.to_string(),
            short_name: short_name.to_string(),
            abbreviation: abbr.to_string(),
            played: 10,
            won: 7,
            drawn: 2,
            lost: 1,
            gf: 20,
            ga: 8,
            gd: 12,
            points: 23,
        }
    }

    #[test]
    fn read_unread_and_open_article_transitions() {
        let cache = AppStateCache {
            articles: vec![
                sample_article("a1", "https://example.com/a1"),
                sample_article("a2", ""),
                sample_article("a3", "https://example.com/a3"),
            ],
            ..Default::default()
        };

        let mut app = App::new(Config::default(), cache, false);
        assert_eq!(app.unread_count(), 3);
        assert!(!app.is_read("a1"));

        // Opening article with URL marks read and returns OpenUrl
        let action = app.open_selected_article();
        assert_eq!(
            action,
            AppAction::OpenUrl("https://example.com/a1".to_string())
        );
        assert!(app.is_read("a1"));
        assert_eq!(app.unread_count(), 2);

        // Toggling read on selected article marks it unread again
        assert_eq!(app.toggle_selected_read(), AppAction::SaveState);
        assert!(!app.is_read("a1"));
        assert_eq!(app.unread_count(), 3);

        // Move down to article without URL and open -> marks read and returns SaveState
        app.move_down();
        assert_eq!(app.selected_article().map(|a| a.id.as_str()), Some("a2"));
        assert_eq!(app.open_selected_article(), AppAction::SaveState);
        assert!(app.is_read("a2"));
        assert_eq!(app.unread_count(), 2);

        // Mark all read -> marks remaining unread articles and returns SaveState
        assert_eq!(app.mark_all_read(), AppAction::SaveState);
        assert_eq!(app.unread_count(), 0);
        assert!(app.is_read("a1"));
        assert!(app.is_read("a2"));
        assert!(app.is_read("a3"));

        // Marking all read again when already read is a no-op
        assert_eq!(app.mark_all_read(), AppAction::None);

        // State cache round-trip preserves read IDs
        let saved = app.to_state_cache();
        assert_eq!(saved.read_article_ids.len(), 3);
    }

    #[test]
    fn team_picker_updates_config_and_triggers_refresh() {
        let pl = CompetitionTable {
            competition: Competition::premier_league(),
            rows: vec![
                sample_row(1, "Liverpool", "Liverpool", "LIV"),
                sample_row(2, "Arsenal", "Arsenal", "ARS"),
                sample_row(3, "Manchester City", "Man City", "MCI"),
            ],
        };
        let ucl = CompetitionTable {
            competition: Competition::champions_league(),
            rows: vec![
                sample_row(1, "Liverpool", "Liverpool", "LIV"),
                sample_row(2, "Real Madrid", "Real Madrid", "RMA"),
            ],
        };

        let mut tables = BTreeMap::new();
        tables.insert("eng.1".to_string(), pl);
        tables.insert("uefa.champions".to_string(), ucl);
        let cache = AppStateCache {
            tables,
            ..Default::default()
        };

        let mut app = App::new(Config::default(), cache, true);
        assert!(app.team_picker_open);
        assert_eq!(app.config.team, "Arsenal");

        // Unique sorted clubs from PL + UCL
        assert_eq!(
            app.filtered_picker_teams(),
            vec!["Arsenal", "Liverpool", "Manchester City", "Real Madrid"]
        );

        // Filter to Manchester City and confirm
        app.team_query = "city".to_string();
        assert_eq!(app.filtered_picker_teams(), vec!["Manchester City"]);
        let actions = app.confirm_team_picker();
        assert_eq!(actions, vec![AppAction::SaveConfig, AppAction::Refresh]);
        assert!(!app.team_picker_open);
        assert!(app.team_query.is_empty());
        assert_eq!(app.config.team, "Manchester City");

        // team_terms includes configured team + short_name deduplicated
        assert_eq!(app.team_terms(), vec!["Manchester City", "Man City"]);

        // open_full_table selects the club's row in PL
        app.open_full_table(Competition::premier_league());
        assert_eq!(app.view, ViewMode::FullTable(Competition::premier_league()));
        assert_eq!(app.table_selected, 2);

        // Re-confirming the same team still persists config (e.g. "don't show again" toggle) without refreshing
        app.team_picker_open = true;
        app.team_query = "Manchester City".to_string();
        assert_eq!(app.confirm_team_picker(), vec![AppAction::SaveConfig]);
        assert!(!app.config.prompt_team_on_start);

        // Toggling off "don't show again" persists prompt_team_on_start = true
        app.team_picker_open = true;
        app.toggle_dont_show_picker_again();
        assert_eq!(app.cancel_team_picker(), vec![AppAction::SaveConfig]);
        assert!(app.config.prompt_team_on_start);

        // Custom team query not in tables falls back to trimmed query
        app.team_picker_open = true;
        app.team_query = "  Wrexham  ".to_string();
        let actions = app.confirm_team_picker();
        assert_eq!(actions, vec![AppAction::SaveConfig, AppAction::Refresh]);
        assert_eq!(app.config.team, "Wrexham");
    }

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

        app.open_fixtures();
        assert_eq!(app.fixtures_scroll, 0);
    }
}
