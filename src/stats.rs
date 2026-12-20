use anyhow::{Context, Result};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use tap::{Pipe, Tap};

use crate::matchday::summary_url;
use crate::standings::Competition;

pub fn roster_url(comp: &Competition, team_id: &str) -> String {
    format!(
        "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/teams/{team_id}/roster",
        comp.slug()
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerStat {
    pub name: String,
    pub jersey: String,
    pub position: String,
    pub appearances: u32,
    pub goals: u32,
    pub assists: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadToHeadMatch {
    pub date: String,
    pub home_team: String,
    pub away_team: String,
    pub home_score: u32,
    pub away_score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadToHead {
    pub title: String,
    pub summary: String,
    pub matches: Vec<HeadToHeadMatch>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClubStats {
    pub top_scorers: Vec<PlayerStat>,
    pub top_assisters: Vec<PlayerStat>,
    pub head_to_head: Option<HeadToHead>,
}

#[derive(Debug, Deserialize)]
struct EspnRosterResponse {
    #[serde(default)]
    athletes: Vec<EspnRosterAthlete>,
}

#[derive(Debug, Deserialize)]
struct EspnRosterAthlete {
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(default)]
    jersey: Option<String>,
    #[serde(default)]
    position: Option<EspnPos>,
    #[serde(default)]
    statistics: Option<EspnAthleteStats>,
}

#[derive(Debug, Deserialize)]
struct EspnPos {
    #[serde(default)]
    abbreviation: String,
}

#[derive(Debug, Deserialize)]
struct EspnAthleteStats {
    #[serde(default)]
    splits: Option<EspnSplits>,
}

#[derive(Debug, Deserialize)]
struct EspnSplits {
    #[serde(default)]
    categories: Vec<EspnStatCategory>,
}

#[derive(Debug, Deserialize)]
struct EspnStatCategory {
    #[serde(default)]
    stats: Vec<EspnStatItem>,
}

#[derive(Debug, Deserialize)]
struct EspnStatItem {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct EspnH2hSummaryResponse {
    #[serde(default)]
    seasonseries: Vec<EspnSeries>,
}

#[derive(Debug, Deserialize)]
struct EspnSeries {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    events: Vec<EspnSeriesEvent>,
}

#[derive(Debug, Deserialize)]
struct EspnSeriesEvent {
    #[serde(default)]
    date: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    competitors: Vec<EspnSeriesCompetitor>,
}

#[derive(Debug, Deserialize)]
struct EspnSeriesCompetitor {
    #[serde(rename = "homeAway", default)]
    home_away: String,
    #[serde(default)]
    score: Option<serde_json::Value>,
    #[serde(default)]
    team: EspnSeriesTeam,
}

#[derive(Debug, Default, Deserialize)]
struct EspnSeriesTeam {
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(rename = "shortDisplayName", default)]
    short_display_name: Option<String>,
}

fn parse_score(val: Option<&serde_json::Value>) -> u32 {
    val.and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().map(|f| f.round().max(0.0) as u64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    })
    .unwrap_or(0) as u32
}

pub fn parse_roster_leaders(body: &str) -> Result<(Vec<PlayerStat>, Vec<PlayerStat>)> {
    let players: Vec<PlayerStat> = serde_json::from_str::<EspnRosterResponse>(body)
        .context("failed parsing ESPN roster JSON")?
        .athletes
        .into_iter()
        .filter(|a| !a.display_name.trim().is_empty())
        .map(|a| {
            let mut appearances = 0u32;
            let mut goals = 0u32;
            let mut assists = 0u32;
            if let Some(splits) = a.statistics.and_then(|s| s.splits) {
                for stat in splits.categories.into_iter().flat_map(|c| c.stats) {
                    let v = stat.value.unwrap_or(0.0).round().max(0.0) as u32;
                    match stat.name.as_str() {
                        "appearances" => appearances = v,
                        "totalGoals" => goals = v,
                        "goalAssists" => assists = v,
                        _ => {}
                    }
                }
            }
            PlayerStat {
                name: a.display_name,
                jersey: a.jersey.unwrap_or_default(),
                position: a.position.map(|p| p.abbreviation).unwrap_or_default(),
                appearances,
                goals,
                assists,
            }
        })
        .collect();

    let scorers = players
        .iter()
        .filter(|p| p.goals > 0)
        .cloned()
        .collect::<Vec<_>>()
        .tap_mut(|list| {
            list.sort_by(|a, b| {
                b.goals
                    .cmp(&a.goals)
                    .then_with(|| b.assists.cmp(&a.assists))
                    .then_with(|| a.appearances.cmp(&b.appearances))
                    .then_with(|| a.name.cmp(&b.name))
            });
            list.truncate(6);
        });

    let assisters = players
        .into_iter()
        .filter(|p| p.assists > 0)
        .collect::<Vec<_>>()
        .tap_mut(|list| {
            list.sort_by(|a, b| {
                b.assists
                    .cmp(&a.assists)
                    .then_with(|| b.goals.cmp(&a.goals))
                    .then_with(|| a.appearances.cmp(&b.appearances))
                    .then_with(|| a.name.cmp(&b.name))
            });
            list.truncate(6);
        });

    Ok((scorers, assisters))
}

pub fn parse_head_to_head(body: &str) -> Result<Option<HeadToHead>> {
    serde_json::from_str::<EspnH2hSummaryResponse>(body)
        .context("failed parsing ESPN match summary JSON for H2H")?
        .seasonseries
        .into_iter()
        .find(|s| s.kind == "head-to-head" || !s.events.is_empty())
        .map(|series| {
            let matches = series
                .events
                .into_iter()
                .filter(|e| e.status == "post" || e.competitors.iter().any(|c| c.score.is_some()))
                .filter_map(|e| {
                    let home = e.competitors.iter().find(|c| c.home_away == "home")?;
                    let away = e.competitors.iter().find(|c| c.home_away == "away")?;
                    let date = DateTime::parse_from_rfc3339(&e.date)
                        .ok()
                        .map(|dt| dt.format("%d %b %Y").to_string())
                        .unwrap_or_else(|| e.date.chars().take(10).collect());
                    let label = |t: &EspnSeriesTeam| {
                        t.short_display_name
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&t.display_name)
                            .to_string()
                    };
                    Some(HeadToHeadMatch {
                        date,
                        home_team: label(&home.team),
                        away_team: label(&away.team),
                        home_score: parse_score(home.score.as_ref()),
                        away_score: parse_score(away.score.as_ref()),
                    })
                })
                .take(5)
                .collect();

            HeadToHead {
                title: series.title,
                summary: series.summary,
                matches,
            }
        })
        .pipe(Ok)
}

pub async fn fetch_club_stats(
    client: &reqwest::Client,
    primary_comp: &Competition,
    team_id: &str,
    next_event: Option<(&Competition, &str)>,
) -> ClubStats {
    let roster_fut = async {
        if team_id.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let url = roster_url(primary_comp, team_id);
        let Ok(resp) = client.get(&url).send().await else {
            return (Vec::new(), Vec::new());
        };
        let Ok(ok) = resp.error_for_status() else {
            return (Vec::new(), Vec::new());
        };
        let Ok(body) = ok.text().await else {
            return (Vec::new(), Vec::new());
        };
        parse_roster_leaders(&body).unwrap_or_default()
    };

    let h2h_fut = async {
        let (comp, ev_id) = next_event?;
        let url = summary_url(comp, ev_id);
        let resp = client.get(&url).send().await.ok()?;
        let body = resp.error_for_status().ok()?.text().await.ok()?;
        parse_head_to_head(&body).ok().flatten()
    };

    let ((top_scorers, top_assisters), head_to_head) = tokio::join!(roster_fut, h2h_fut);
    ClubStats {
        top_scorers,
        top_assisters,
        head_to_head,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_roster_scorers_and_assisters_and_h2h() {
        let roster = r#"{
          "athletes": [
            {
              "displayName": "Bukayo Saka",
              "jersey": "7",
              "position": { "abbreviation": "F" },
              "statistics": { "splits": { "categories": [{ "stats": [
                { "name": "appearances", "value": 15.0 },
                { "name": "totalGoals", "value": 9.0 },
                { "name": "goalAssists", "value": 6.0 }
              ]}]}}
            },
            {
              "displayName": "Martin Odegaard",
              "jersey": "8",
              "position": { "abbreviation": "M" },
              "statistics": { "splits": { "categories": [{ "stats": [
                { "name": "appearances", "value": 14.0 },
                { "name": "totalGoals", "value": 4.0 },
                { "name": "goalAssists", "value": 8.0 }
              ]}]}}
            }
          ]
        }"#;

        let (scorers, assisters) = parse_roster_leaders(roster).unwrap();
        assert_eq!(scorers.len(), 2);
        assert_eq!(scorers[0].name, "Bukayo Saka");
        assert_eq!(scorers[0].goals, 9);
        assert_eq!(assisters[0].name, "Martin Odegaard");
        assert_eq!(assisters[0].assists, 8);

        let summary = r#"{
          "seasonseries": [{
            "type": "head-to-head",
            "title": "Arsenal vs. Manchester United",
            "summary": "Series tied 2-2-1",
            "events": [{
              "date": "2026-01-25T16:30:00Z",
              "status": "post",
              "competitors": [
                { "homeAway": "home", "score": "2", "team": { "displayName": "Arsenal", "shortDisplayName": "Arsenal" } },
                { "homeAway": "away", "score": "1", "team": { "displayName": "Manchester United", "shortDisplayName": "Man Utd" } }
              ]
            }]
          }]
        }"#;
        let h2h = parse_head_to_head(summary).unwrap().expect("h2h");
        assert_eq!(h2h.summary, "Series tied 2-2-1");
        assert_eq!(h2h.matches.len(), 1);
        assert_eq!(h2h.matches[0].home_score, 2);
    }
}
