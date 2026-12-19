use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tap::{Pipe, Tap};

pub const PREMIER_LEAGUE_SLUG: &str = "eng.1";
pub const CHAMPIONS_LEAGUE_SLUG: &str = "uefa.champions";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Competition(pub String);

impl Competition {
    pub fn new(slug: impl Into<String>) -> Self {
        Self(slug.into().trim().to_lowercase())
    }

    pub fn premier_league() -> Self {
        Self(PREMIER_LEAGUE_SLUG.to_string())
    }

    pub fn champions_league() -> Self {
        Self(CHAMPIONS_LEAGUE_SLUG.to_string())
    }

    pub fn slug(&self) -> &str {
        &self.0
    }

    pub fn title(&self) -> &str {
        match self.0.as_str() {
            "eng.1" => "Premier League",
            "uefa.champions" => "UEFA Champions League",
            "uefa.europa" => "UEFA Europa League",
            "uefa.europa.conf" => "UEFA Conference League",
            "eng.fa" => "FA Cup",
            "eng.league_cup" => "Carabao Cup",
            "eng.w.1" => "Women's Super League",
            "esp.1" => "La Liga",
            "ita.1" => "Serie A",
            "ger.1" => "Bundesliga",
            "fra.1" => "Ligue 1",
            other => other,
        }
    }

    pub fn short_tag(&self) -> String {
        match self.0.as_str() {
            "eng.1" => "PL".to_string(),
            "uefa.champions" => "UCL".to_string(),
            "uefa.europa" => "UEL".to_string(),
            "uefa.europa.conf" => "UECL".to_string(),
            "eng.fa" => "FAC".to_string(),
            "eng.league_cup" => "EFL".to_string(),
            "eng.w.1" => "WSL".to_string(),
            "esp.1" => "LAL".to_string(),
            "ita.1" => "SA".to_string(),
            "ger.1" => "BUN".to_string(),
            "fra.1" => "L1".to_string(),
            other => other.to_uppercase(),
        }
    }

    /// Domestic knockout cups don't have league standings tables, only scoreboards/schedules/lineups.
    pub fn has_standings(&self) -> bool {
        !matches!(self.0.as_str(), "eng.fa" | "eng.league_cup")
    }

    pub fn standings_url(&self) -> String {
        format!(
            "https://site.api.espn.com/apis/v2/sports/soccer/{}/standings",
            self.0
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamRow {
    #[serde(default)]
    pub team_id: String,
    #[serde(default)]
    pub logo_url: String,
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
    pub fn find_team_index(&self, query: &str) -> Option<usize> {
        query
            .trim()
            .to_lowercase()
            .pipe(|needle| (!needle.is_empty()).then_some(needle))
            .and_then(|needle| {
                self.rows
                    .iter()
                    .position(|row| {
                        row.name.to_lowercase() == needle
                            || row.short_name.to_lowercase() == needle
                            || row.abbreviation.to_lowercase() == needle
                    })
                    .or_else(|| {
                        self.rows.iter().position(|row| {
                            let name = row.name.to_lowercase();
                            let short = row.short_name.to_lowercase();
                            name.contains(&needle)
                                || short.contains(&needle)
                                || (!short.is_empty() && needle.contains(&short))
                        })
                    })
            })
    }

    pub fn find_team(&self, query: &str) -> Option<&TeamRow> {
        self.find_team_index(query)
            .and_then(|idx| self.rows.get(idx))
    }

    pub fn context_rows(&self, query: &str, window: usize) -> Vec<(&TeamRow, bool)> {
        let len = self.rows.len();
        let count = window.min(len);
        if count == 0 {
            return Vec::new();
        }

        self.find_team_index(query)
            .map(|idx| {
                idx.saturating_sub(count / 2)
                    .min(len - count)
                    .pipe(|start| (start..start + count).map(|i| (&self.rows[i], i == idx)).collect())
            })
            .unwrap_or_else(|| self.rows.iter().take(count).map(|row| (row, false)).collect())
    }
}

#[derive(Debug, Deserialize)]
struct EspnResponse {
    #[serde(default)]
    children: Vec<EspnChild>,
    #[serde(default)]
    standings: Option<EspnStandings>,
}

#[derive(Debug, Deserialize)]
struct EspnChild {
    #[serde(default)]
    standings: Option<EspnStandings>,
}

#[derive(Debug, Deserialize)]
struct EspnStandings {
    #[serde(default)]
    entries: Vec<EspnEntry>,
}

#[derive(Debug, Deserialize)]
struct EspnEntry {
    team: EspnTeam,
    #[serde(default)]
    stats: Vec<EspnStat>,
}

#[derive(Debug, Deserialize)]
struct EspnLogo {
    #[serde(default)]
    href: String,
}

#[derive(Debug, Deserialize)]
struct EspnTeam {
    #[serde(default)]
    id: String,
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(rename = "shortDisplayName", default)]
    short_display_name: Option<String>,
    #[serde(default)]
    abbreviation: String,
    #[serde(default)]
    logos: Vec<EspnLogo>,
}

#[derive(Debug, Deserialize)]
struct EspnStat {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    value: Option<f64>,
    #[serde(rename = "displayValue", default)]
    display_value: Option<String>,
}

fn stat_i64(stats: &[EspnStat], stat_name: &str) -> Option<i64> {
    stats
        .iter()
        .find(|s| s.name.as_deref() == Some(stat_name))
        .and_then(|stat| {
            stat.value.map(|v| v.round() as i64).or_else(|| {
                stat.display_value
                    .as_deref()
                    .map(str::trim)
                    .and_then(|trimmed| {
                        trimmed
                            .parse::<i64>()
                            .ok()
                            .or_else(|| trimmed.parse::<f64>().ok().map(|v| v.round() as i64))
                    })
            })
        })
}

fn stat_u32(stats: &[EspnStat], stat_name: &str) -> Option<u32> {
    stat_i64(stats, stat_name).map(|v| v.max(0) as u32)
}

fn entry_to_team_row(idx: usize, entry: EspnEntry) -> TeamRow {
    let name = entry.team.display_name;
    let short_name = entry
        .team
        .short_display_name
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| name.clone());
    let gf = stat_u32(&entry.stats, "pointsFor").unwrap_or(0);
    let ga = stat_u32(&entry.stats, "pointsAgainst").unwrap_or(0);

    TeamRow {
        team_id: entry.team.id,
        logo_url: entry
            .team
            .logos
            .into_iter()
            .map(|l| l.href)
            .find(|h| !h.is_empty())
            .unwrap_or_default(),
        rank: stat_u32(&entry.stats, "rank").unwrap_or((idx + 1) as u32),
        name,
        short_name,
        abbreviation: entry.team.abbreviation,
        played: stat_u32(&entry.stats, "gamesPlayed").unwrap_or(0),
        won: stat_u32(&entry.stats, "wins").unwrap_or(0),
        drawn: stat_u32(&entry.stats, "ties").unwrap_or(0),
        lost: stat_u32(&entry.stats, "losses").unwrap_or(0),
        gf,
        ga,
        gd: stat_i64(&entry.stats, "pointDifferential")
            .map(|v| v as i32)
            .unwrap_or_else(|| gf as i32 - ga as i32),
        points: stat_u32(&entry.stats, "points").unwrap_or(0),
    }
}

pub fn parse_espn_standings(competition: Competition, body: &str) -> Result<CompetitionTable> {
    serde_json::from_str::<EspnResponse>(body)
        .with_context(|| {
            format!(
                "failed to parse ESPN {} standings JSON",
                competition.title()
            )
        })?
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

pub async fn fetch_standings(
    client: &reqwest::Client,
    competition: &Competition,
) -> Result<CompetitionTable> {
    let url = competition.standings_url();
    let response = client
        .get(&url)
        .send()
        .await
        .with_context(|| {
            format!(
                "failed to fetch {} standings from {url}",
                competition.title()
            )
        })?
        .error_for_status()
        .with_context(|| {
            format!(
                "HTTP error fetching {} standings from {url}",
                competition.title()
            )
        })?;

    let body = response.text().await.with_context(|| {
        format!(
            "failed to read {} standings response body",
            competition.title()
        )
    })?;

    parse_espn_standings(competition.clone(), &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ESPN_JSON: &str = r#"{
        "children": [
            {
                "standings": {
                    "entries": [
                        {
                            "team": {
                                "displayName": "Manchester City",
                                "shortDisplayName": "Man City",
                                "abbreviation": "MCI"
                            },
                            "stats": [
                                { "name": "rank", "displayValue": "2" },
                                { "name": "gamesPlayed", "value": 28 },
                                { "name": "wins", "value": 19 },
                                { "name": "ties", "value": 6 },
                                { "name": "losses", "value": 3 },
                                { "name": "pointsFor", "value": 63 },
                                { "name": "pointsAgainst", "value": 28 },
                                { "name": "pointDifferential", "displayValue": "+35" },
                                { "name": "points", "displayValue": "63" }
                            ]
                        },
                        {
                            "team": {
                                "displayName": "Liverpool",
                                "shortDisplayName": "Liverpool",
                                "abbreviation": "LIV"
                            },
                            "stats": [
                                { "name": "rank", "value": 1 },
                                { "name": "gamesPlayed", "value": 28 },
                                { "name": "wins", "value": 20 },
                                { "name": "ties", "value": 5 },
                                { "name": "losses", "value": 3 },
                                { "name": "pointsFor", "value": 65 },
                                { "name": "pointsAgainst", "value": 25 },
                                { "name": "pointDifferential", "value": 40 },
                                { "name": "points", "value": 65 }
                            ]
                        },
                        {
                            "team": {
                                "displayName": "Arsenal",
                                "shortDisplayName": "Arsenal",
                                "abbreviation": "ARS"
                            },
                            "stats": [
                                { "name": "rank", "value": 3 },
                                { "name": "gamesPlayed", "value": 28 },
                                { "name": "wins", "value": 18 },
                                { "name": "ties", "value": 7 },
                                { "name": "losses", "value": 3 },
                                { "name": "pointsFor", "value": 59 },
                                { "name": "pointsAgainst", "value": 24 },
                                { "name": "pointDifferential", "value": 35 },
                                { "name": "points", "value": 61 }
                            ]
                        }
                    ]
                }
            }
        ]
    }"#;

    #[test]
    fn parses_espn_standings_and_matches_team_variants() {
        let table = parse_espn_standings(Competition::premier_league(), SAMPLE_ESPN_JSON)
            .expect("parse standings");

        assert_eq!(table.competition, Competition::premier_league());
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0].rank, 1);
        assert_eq!(table.rows[0].name, "Liverpool");
        assert_eq!(table.rows[1].rank, 2);
        assert_eq!(table.rows[1].name, "Manchester City");
        assert_eq!(table.rows[1].gd, 35);
        assert_eq!(table.rows[1].points, 63);
        assert_eq!(table.rows[2].rank, 3);
        assert_eq!(table.rows[2].name, "Arsenal");

        // Exact match (case-insensitive)
        let arsenal = table.find_team("arsenal").expect("match Arsenal");
        assert_eq!(arsenal.abbreviation, "ARS");

        // Short name match
        let man_city = table.find_team("Man City").expect("match Man City");
        assert_eq!(man_city.name, "Manchester City");

        // Abbreviation match
        let liverpool = table.find_team("LIV").expect("match LIV");
        assert_eq!(liverpool.name, "Liverpool");

        // Absent team
        assert!(table.find_team("Barcelona").is_none());
    }

    #[test]
    fn context_rows_highlights_matched_team() {
        let make_row = |rank: u32, name: &str, short: &str, abbr: &str| TeamRow {
            team_id: rank.to_string(),
            logo_url: String::new(),
            rank,
            name: name.to_string(),
            short_name: short.to_string(),
            abbreviation: abbr.to_string(),
            played: 28,
            won: 20 - rank,
            drawn: 4,
            lost: 4 + rank,
            gf: 60 - rank,
            ga: 25 + rank,
            gd: 35 - (rank as i32 * 2),
            points: 64 - rank * 3,
        };

        let table = CompetitionTable {
            competition: Competition::premier_league(),
            rows: vec![
                make_row(1, "Liverpool", "Liverpool", "LIV"),
                make_row(2, "Manchester City", "Man City", "MCI"),
                make_row(3, "Arsenal", "Arsenal", "ARS"),
                make_row(4, "Aston Villa", "Aston Villa", "AVL"),
                make_row(5, "Tottenham Hotspur", "Tottenham", "TOT"),
                make_row(6, "Newcastle United", "Newcastle", "NEW"),
            ],
        };

        // Centered around rank 4 (index 3) with window 3 -> ranks 3, 4, 5
        let centered = table.context_rows("Aston Villa", 3);
        assert_eq!(centered.len(), 3);
        assert_eq!(centered[0].0.rank, 3);
        assert!(!centered[0].1);
        assert_eq!(centered[1].0.rank, 4);
        assert!(centered[1].1);
        assert_eq!(centered[2].0.rank, 5);
        assert!(!centered[2].1);

        // Absent team -> top window rows, none highlighted
        let absent = table.context_rows("Barcelona", 3);
        assert_eq!(absent.len(), 3);
        assert_eq!(absent[0].0.rank, 1);
        assert_eq!(absent[1].0.rank, 2);
        assert_eq!(absent[2].0.rank, 3);
        assert!(absent.iter().all(|(_, matched)| !matched));
    }
}
