use std::collections::BTreeMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use tap::{Pipe, Tap};

use crate::standings::Competition;

pub fn scoreboard_url(comp: &Competition) -> String {
    format!(
        "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/scoreboard",
        comp.slug()
    )
}

pub fn schedule_url(comp: &Competition, team_id: &str, upcoming: bool) -> String {
    let suffix = if upcoming { "?fixture=true" } else { "" };
    format!(
        "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/teams/{team_id}/schedule{suffix}",
        comp.slug()
    )
}

pub fn summary_url(comp: &Competition, event_id: &str) -> String {
    format!(
        "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/summary?event={event_id}",
        comp.slug()
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormResult {
    Win,
    Draw,
    Loss,
}

impl FormResult {
    pub fn letter(&self) -> &'static str {
        match self {
            Self::Win => "W",
            Self::Draw => "D",
            Self::Loss => "L",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchEventNote {
    pub minute: String,
    pub player: String,
    pub is_red_card: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveMatch {
    pub event_id: String,
    pub competition: Competition,
    pub clock: String,
    pub home_team: String,
    pub away_team: String,
    pub home_score: u32,
    pub away_score: u32,
    pub events: Vec<MatchEventNote>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpcomingFixture {
    pub event_id: String,
    pub competition: Competition,
    pub kickoff_unix: i64,
    pub home_team: String,
    pub away_team: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletedMatch {
    pub event_id: String,
    pub competition: Competition,
    pub date_unix: i64,
    pub opponent: String,
    pub team_score: u32,
    pub opponent_score: u32,
    pub result: FormResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineupPlayer {
    pub jersey: String,
    pub name: String,
    pub position: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamLineup {
    pub team_id: String,
    pub team_name: String,
    pub home_away: String,
    pub formation: String,
    pub starters: Vec<LineupPlayer>,
    pub substitutes: Vec<LineupPlayer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchLineups {
    pub event_id: String,
    pub competition: Competition,
    pub label: String,
    pub teams: Vec<TeamLineup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RivalMatch {
    pub rival_name: String,
    pub competition: Competition,
    pub is_live: bool,
    pub status: String,
    pub home_team: String,
    pub away_team: String,
    pub home_score: u32,
    pub away_score: u32,
}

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

impl MatchdayInfo {
    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }
}

#[derive(Debug, Deserialize)]
struct EspnEventsResponse {
    #[serde(default)]
    events: Vec<EspnEvent>,
}

#[derive(Debug, Deserialize)]
struct EspnEvent {
    #[serde(default)]
    id: String,
    #[serde(default)]
    date: String,
    #[serde(default)]
    competitions: Vec<EspnCompetition>,
}

#[derive(Debug, Deserialize)]
struct EspnCompetition {
    #[serde(default)]
    competitors: Vec<EspnCompetitor>,
    #[serde(default)]
    status: Option<EspnStatus>,
    #[serde(default)]
    details: Vec<EspnDetail>,
}

#[derive(Debug, Deserialize)]
struct EspnCompetitor {
    #[serde(rename = "homeAway", default)]
    home_away: String,
    #[serde(default)]
    team: EspnTeamBrief,
    #[serde(default)]
    score: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct EspnTeamBrief {
    #[serde(default)]
    id: String,
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(rename = "shortDisplayName", default)]
    short_display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EspnStatus {
    #[serde(rename = "type", default)]
    kind: Option<EspnStatusType>,
}

#[derive(Debug, Deserialize)]
struct EspnStatusType {
    #[serde(default)]
    state: String,
    #[serde(rename = "shortDetail", default)]
    short_detail: String,
}

#[derive(Debug, Deserialize)]
struct EspnDetail {
    #[serde(rename = "scoringPlay", default)]
    scoring_play: bool,
    #[serde(rename = "redCard", default)]
    red_card: bool,
    #[serde(default)]
    clock: Option<EspnClock>,
    #[serde(rename = "athletesInvolved", default)]
    athletes_involved: Vec<EspnAthlete>,
}

#[derive(Debug, Deserialize)]
struct EspnClock {
    #[serde(rename = "displayValue", default)]
    display_value: String,
}

#[derive(Debug, Deserialize)]
struct EspnAthlete {
    #[serde(rename = "shortName", default)]
    short_name: String,
    #[serde(rename = "displayName", default)]
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct EspnSummaryResponse {
    #[serde(default)]
    rosters: Vec<EspnRoster>,
}

#[derive(Debug, Deserialize)]
struct EspnRoster {
    #[serde(rename = "homeAway", default)]
    home_away: String,
    #[serde(default)]
    formation: Option<String>,
    #[serde(default)]
    team: EspnTeamBrief,
    #[serde(default)]
    roster: Vec<EspnRosterEntry>,
}

#[derive(Debug, Deserialize)]
struct EspnRosterEntry {
    #[serde(default)]
    starter: bool,
    #[serde(default)]
    jersey: Option<String>,
    #[serde(default)]
    athlete: Option<EspnAthlete>,
    #[serde(default)]
    position: Option<EspnPosition>,
}

#[derive(Debug, Deserialize)]
struct EspnPosition {
    #[serde(default)]
    abbreviation: String,
}

fn parse_score(val: Option<&serde_json::Value>) -> u32 {
    val.and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().map(|f| f.round().max(0.0) as u64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            .or_else(|| {
                v.get("value")
                    .and_then(|n| n.as_f64())
                    .map(|f| f.round().max(0.0) as u64)
            })
            .or_else(|| {
                v.get("displayValue")
                    .and_then(|s| s.as_str())
                    .and_then(|s| s.trim().parse::<u64>().ok())
            })
    })
    .unwrap_or(0) as u32
}

fn parse_espn_date(raw: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .or_else(|| DateTime::parse_from_rfc3339(&raw.replace('Z', ":00Z")).ok())
        .map(|dt| dt.timestamp())
}

fn team_label(team: &EspnTeamBrief) -> String {
    team.short_display_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&team.display_name)
        .to_string()
}

fn competitor_matches(comp: &EspnCompetitor, team_id: &str, team_name: &str) -> bool {
    if !team_id.is_empty() && comp.team.id == team_id {
        return true;
    }
    let needle = team_name.trim().to_lowercase();
    !needle.is_empty()
        && (comp.team.display_name.to_lowercase() == needle
            || comp
                .team
                .short_display_name
                .as_deref()
                .map(|s| s.to_lowercase() == needle)
                .unwrap_or(false))
}

pub fn parse_live_match(
    competition: &Competition,
    body: &str,
    team_id: &str,
    team_name: &str,
) -> Result<Option<LiveMatch>> {
    serde_json::from_str::<EspnEventsResponse>(body)
        .with_context(|| format!("failed parsing {} scoreboard JSON", competition.title()))?
        .events
        .into_iter()
        .find_map(|event| {
            let comp = event.competitions.into_iter().next()?;
            let status = comp.status.and_then(|s| s.kind)?;
            if status.state != "in" {
                return None;
            }
            if !comp
                .competitors
                .iter()
                .any(|c| competitor_matches(c, team_id, team_name))
            {
                return None;
            }
            let home = comp.competitors.iter().find(|c| c.home_away == "home")?;
            let away = comp.competitors.iter().find(|c| c.home_away == "away")?;
            let events = comp
                .details
                .into_iter()
                .filter(|d| d.scoring_play || d.red_card)
                .filter_map(|d| {
                    let player = d
                        .athletes_involved
                        .first()
                        .map(|a| {
                            if !a.short_name.is_empty() {
                                a.short_name.clone()
                            } else {
                                a.display_name.clone()
                            }
                        })
                        .filter(|p| !p.is_empty())?;
                    let minute = d.clock.map(|c| c.display_value).unwrap_or_default();
                    Some(MatchEventNote {
                        minute,
                        player,
                        is_red_card: d.red_card,
                    })
                })
                .collect();

            Some(LiveMatch {
                event_id: event.id,
                competition: competition.clone(),
                clock: status.short_detail,
                home_team: team_label(&home.team),
                away_team: team_label(&away.team),
                home_score: parse_score(home.score.as_ref()),
                away_score: parse_score(away.score.as_ref()),
                events,
            })
        })
        .pipe(Ok)
}

pub fn parse_completed_schedule(
    competition: &Competition,
    body: &str,
    team_id: &str,
    team_name: &str,
) -> Result<Vec<CompletedMatch>> {
    serde_json::from_str::<EspnEventsResponse>(body)
        .with_context(|| format!("failed parsing {} schedule JSON", competition.title()))?
        .events
        .into_iter()
        .filter_map(|event| {
            let date_unix = parse_espn_date(&event.date)?;
            let comp = event.competitions.into_iter().next()?;
            let state = comp.status.and_then(|s| s.kind).map(|k| k.state)?;
            if state != "post" {
                return None;
            }
            let club = comp
                .competitors
                .iter()
                .find(|c| competitor_matches(c, team_id, team_name))?;
            let opp = comp
                .competitors
                .iter()
                .find(|c| !competitor_matches(c, team_id, team_name))?;
            let team_score = parse_score(club.score.as_ref());
            let opponent_score = parse_score(opp.score.as_ref());
            let result = match team_score.cmp(&opponent_score) {
                std::cmp::Ordering::Greater => FormResult::Win,
                std::cmp::Ordering::Equal => FormResult::Draw,
                std::cmp::Ordering::Less => FormResult::Loss,
            };
            Some(CompletedMatch {
                event_id: event.id,
                competition: competition.clone(),
                date_unix,
                opponent: team_label(&opp.team),
                team_score,
                opponent_score,
                result,
            })
        })
        .collect::<Vec<_>>()
        .pipe(Ok)
}

pub fn parse_upcoming_schedule(
    competition: &Competition,
    body: &str,
) -> Result<Vec<UpcomingFixture>> {
    serde_json::from_str::<EspnEventsResponse>(body)
        .with_context(|| format!("failed parsing {} fixtures JSON", competition.title()))?
        .events
        .into_iter()
        .filter_map(|event| {
            let kickoff_unix = parse_espn_date(&event.date)?;
            let comp = event.competitions.into_iter().next()?;
            let state = comp.status.and_then(|s| s.kind).map(|k| k.state)?;
            if state != "pre" {
                return None;
            }
            let home = comp.competitors.iter().find(|c| c.home_away == "home")?;
            let away = comp.competitors.iter().find(|c| c.home_away == "away")?;
            Some(UpcomingFixture {
                event_id: event.id,
                competition: competition.clone(),
                kickoff_unix,
                home_team: team_label(&home.team),
                away_team: team_label(&away.team),
            })
        })
        .collect::<Vec<_>>()
        .pipe(Ok)
}

pub fn parse_lineups(
    competition: &Competition,
    event_id: &str,
    label: &str,
    body: &str,
) -> Result<Option<MatchLineups>> {
    serde_json::from_str::<EspnSummaryResponse>(body)
        .with_context(|| format!("failed parsing {} match summary JSON", competition.title()))?
        .rosters
        .into_iter()
        .map(|roster| {
            let to_player = |e: EspnRosterEntry| LineupPlayer {
                jersey: e.jersey.unwrap_or_default(),
                name: e
                    .athlete
                    .map(|a| {
                        if !a.short_name.is_empty() {
                            a.short_name
                        } else {
                            a.display_name
                        }
                    })
                    .unwrap_or_default(),
                position: e.position.map(|p| p.abbreviation).unwrap_or_default(),
            };
            let (starters, substitutes): (Vec<_>, Vec<_>) =
                roster.roster.into_iter().partition(|e| e.starter);
            TeamLineup {
                team_id: roster.team.id.clone(),
                team_name: team_label(&roster.team),
                home_away: roster.home_away,
                formation: roster.formation.unwrap_or_default(),
                starters: starters.into_iter().map(to_player).collect(),
                substitutes: substitutes.into_iter().map(to_player).collect(),
            }
        })
        .filter(|t| !t.starters.is_empty())
        .collect::<Vec<_>>()
        .pipe(|teams| {
            if teams.is_empty() {
                Ok(None)
            } else {
                Ok(Some(MatchLineups {
                    event_id: event_id.to_string(),
                    competition: competition.clone(),
                    label: label.to_string(),
                    teams,
                }))
            }
        })
}

pub fn format_countdown(kickoff_unix: i64, now_unix: i64) -> String {
    let diff = kickoff_unix - now_unix;
    if diff <= 0 {
        return "soon".to_string();
    }
    if diff < 3_600 {
        format!("in {}m", (diff / 60).max(1))
    } else if diff < 86_400 {
        format!("in {}h", diff / 3_600)
    } else {
        format!("in {}d", diff / 86_400)
    }
}

pub fn format_local_kickoff(kickoff_unix: i64) -> String {
    DateTime::<Utc>::from_timestamp(kickoff_unix, 0)
        .map(|dt| dt.with_timezone(&Local).format("%a %d %b %H:%M").to_string())
        .unwrap_or_default()
}

pub fn upcoming_fixtures_by_comp(
    batches: Vec<(String, Vec<UpcomingFixture>)>,
    now_unix: i64,
    per_comp_limit: usize,
) -> BTreeMap<String, Vec<UpcomingFixture>> {
    let mut grouped: BTreeMap<String, Vec<UpcomingFixture>> = BTreeMap::new();
    for (slug, fixtures) in batches {
        let mut valid: Vec<UpcomingFixture> = fixtures
            .into_iter()
            .filter(|f| f.kickoff_unix >= now_unix - 7_200)
            .collect();
        if valid.is_empty() {
            continue;
        }
        grouped.entry(slug).or_default().append(&mut valid);
    }
    for fixtures in grouped.values_mut() {
        fixtures.sort_by_key(|f| f.kickoff_unix);
        fixtures.truncate(per_comp_limit);
    }
    grouped.retain(|_, fixtures| !fixtures.is_empty());
    grouped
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
            let needle = term.trim().to_lowercase();
            !needle.is_empty()
                && (lower == needle || lower.contains(&needle) || needle.contains(&lower))
        })
    };

    let home_matches = matches_team(&fixture.home_team);
    let away_matches = matches_team(&fixture.away_team);

    match (home_matches, away_matches) {
        (true, false) => (Some("H"), fixture.away_team.clone()),
        (false, true) => (Some("A"), fixture.home_team.clone()),
        _ => (None, format!("{} vs {}", fixture.home_team, fixture.away_team)),
    }
}

pub fn parse_rival_matches(
    competition: &Competition,
    body: &str,
    rivals: &[String],
) -> Result<Vec<RivalMatch>> {
    if rivals.is_empty() {
        return Ok(Vec::new());
    }
    let parsed = serde_json::from_str::<EspnEventsResponse>(body)
        .with_context(|| format!("failed parsing {} scoreboard JSON", competition.title()))?;

    let mut out = Vec::new();
    for rival in rivals.iter().take(2) {
        let needle = rival.trim().to_lowercase();
        if needle.is_empty() {
            continue;
        }
        for event in &parsed.events {
            let Some(comp) = event.competitions.first() else {
                continue;
            };
            let matches_rival = comp.competitors.iter().any(|c| {
                let disp = c.team.display_name.to_lowercase();
                let short = c
                    .team
                    .short_display_name
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase();
                disp == needle
                    || short == needle
                    || disp.contains(&needle)
                    || (!short.is_empty() && needle.contains(&short))
            });
            if !matches_rival {
                continue;
            }
            let (Some(home), Some(away)) = (
                comp.competitors.iter().find(|c| c.home_away == "home"),
                comp.competitors.iter().find(|c| c.home_away == "away"),
            ) else {
                continue;
            };
            let status_kind = comp.status.as_ref().and_then(|s| s.kind.as_ref());
            let state = status_kind.map(|k| k.state.as_str()).unwrap_or("");
            let status = status_kind
                .map(|k| k.short_detail.clone())
                .unwrap_or_default();
            out.push(RivalMatch {
                rival_name: rival.clone(),
                competition: competition.clone(),
                is_live: state == "in",
                status,
                home_team: team_label(&home.team),
                away_team: team_label(&away.team),
                home_score: parse_score(home.score.as_ref()),
                away_score: parse_score(away.score.as_ref()),
            });
            break;
        }
    }
    Ok(out)
}

pub async fn fetch_matchday(
    client: &reqwest::Client,
    competitions: &[Competition],
    team_id: &str,
    team_name: &str,
    rivals: &[String],
) -> MatchdayInfo {
    let scoreboard_futs = competitions.iter().map(|comp| {
        let url = scoreboard_url(comp);
        async move {
            let resp = client.get(&url).send().await.ok()?;
            let body = resp.error_for_status().ok()?.text().await.ok()?;
            Some((comp.clone(), body))
        }
    });

    let completed_futs = competitions.iter().map(|comp| async move {
        if team_id.is_empty() {
            return Vec::new();
        }
        let url = schedule_url(comp, team_id, false);
        let Ok(resp) = client.get(&url).send().await else {
            return Vec::new();
        };
        let Ok(ok) = resp.error_for_status() else {
            return Vec::new();
        };
        let Ok(body) = ok.text().await else {
            return Vec::new();
        };
        parse_completed_schedule(comp, &body, team_id, team_name).unwrap_or_default()
    });

    let upcoming_futs = competitions.iter().map(|comp| {
        let slug = comp.slug().to_string();
        async move {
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
            (slug, parse_upcoming_schedule(comp, &body).unwrap_or_default())
        }
    });

    let (scoreboards, completed_batches, upcoming_batches) = tokio::join!(
        futures::future::join_all(scoreboard_futs),
        futures::future::join_all(completed_futs),
        futures::future::join_all(upcoming_futs),
    );

    let boards: Vec<(Competition, String)> = scoreboards.into_iter().flatten().collect();
    let live = boards
        .iter()
        .find_map(|(comp, body)| parse_live_match(comp, body, team_id, team_name).ok().flatten());

    let mut seen_rivals = std::collections::HashSet::new();
    let rival_matches: Vec<RivalMatch> = boards
        .iter()
        .flat_map(|(comp, body)| parse_rival_matches(comp, body, rivals).unwrap_or_default())
        .filter(|rm| seen_rivals.insert(rm.rival_name.to_lowercase()))
        .take(2)
        .collect();

    let recent_form = completed_batches
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .tap_mut(|items| items.sort_by_key(|a| std::cmp::Reverse(a.date_unix)))
        .into_iter()
        .take(5)
        .collect::<Vec<_>>();

    let now = Utc::now().timestamp();
    let upcoming_by_comp = upcoming_fixtures_by_comp(upcoming_batches, now, 3);
    let next_fixture = upcoming_by_comp
        .values()
        .flatten()
        .min_by_key(|f| f.kickoff_unix)
        .cloned();

    // Fetch line-ups: prefer live match, then upcoming fixture (if announced), else most recent completed match
    let mut lineup_candidates: Vec<(Competition, String, &'static str)> = Vec::new();
    if let Some(ref m) = live {
        lineup_candidates.push((m.competition.clone(), m.event_id.clone(), "Live Line-ups"));
    }
    if let Some(ref f) = next_fixture {
        lineup_candidates.push((f.competition.clone(), f.event_id.clone(), "Upcoming Line-ups"));
    }
    if let Some(last) = recent_form.first() {
        lineup_candidates.push((
            last.competition.clone(),
            last.event_id.clone(),
            "Last Match Line-ups",
        ));
    }

    let mut lineups = None;
    for (comp, ev_id, label) in lineup_candidates {
        let url = summary_url(&comp, &ev_id);
        if let Ok(resp) = client.get(&url).send().await {
            if let Ok(ok) = resp.error_for_status() {
                if let Ok(body) = ok.text().await {
                    if let Ok(Some(parsed)) = parse_lineups(&comp, &ev_id, label, &body) {
                        lineups = Some(parsed);
                        break;
                    }
                }
            }
        }
    }

    MatchdayInfo {
        live,
        next_fixture,
        upcoming_by_comp,
        recent_form,
        lineups,
        rival_matches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_match_with_scorers_and_red_cards() {
        let json = r#"{
          "events": [{
            "id": "401",
            "date": "2026-12-19T15:00Z",
            "competitions": [{
              "status": { "type": { "state": "in", "shortDetail": "67'" } },
              "competitors": [
                { "homeAway": "home", "team": { "id": "359", "displayName": "Arsenal", "shortDisplayName": "Arsenal" }, "score": "2" },
                { "homeAway": "away", "team": { "id": "360", "displayName": "Manchester United", "shortDisplayName": "Man Utd" }, "score": "1" }
              ],
              "details": [
                { "scoringPlay": true, "redCard": false, "clock": { "displayValue": "23'" }, "athletesInvolved": [{ "shortName": "B. Saka", "displayName": "Bukayo Saka" }] },
                { "scoringPlay": false, "redCard": true, "clock": { "displayValue": "58'" }, "athletesInvolved": [{ "shortName": "Casemiro", "displayName": "Casemiro" }] }
              ]
            }]
          }]
        }"#;

        let live = parse_live_match(&Competition::premier_league(), json, "359", "Arsenal")
            .unwrap()
            .expect("live match");
        assert_eq!(live.clock, "67'");
        assert_eq!(live.home_score, 2);
        assert_eq!(live.away_score, 1);
        assert_eq!(live.events.len(), 2);
        assert_eq!(live.events[0].player, "B. Saka");
        assert!(live.events[1].is_red_card);
    }

    #[test]
    fn parses_form_upcoming_and_lineups() {
        let sched = r#"{
          "events": [{
            "id": "500",
            "date": "2026-12-13T14:00Z",
            "competitions": [{
              "status": { "type": { "state": "post", "shortDetail": "FT" } },
              "competitors": [
                { "homeAway": "home", "team": { "id": "359", "displayName": "Arsenal", "shortDisplayName": "Arsenal" }, "score": { "displayValue": "4" } },
                { "homeAway": "away", "team": { "id": "349", "displayName": "AFC Bournemouth", "shortDisplayName": "Bournemouth" }, "score": { "displayValue": "1" } }
              ]
            }]
          }]
        }"#;
        let completed =
            parse_completed_schedule(&Competition::premier_league(), sched, "359", "Arsenal")
                .unwrap();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].result, FormResult::Win);
        assert_eq!(completed[0].opponent, "Bournemouth");

        let summary = r#"{
          "rosters": [{
            "homeAway": "home",
            "formation": "4-3-3",
            "team": { "id": "359", "displayName": "Arsenal" },
            "roster": [
              { "starter": true, "jersey": "22", "athlete": { "shortName": "D. Raya", "displayName": "David Raya" }, "position": { "abbreviation": "G" } },
              { "starter": false, "jersey": "19", "athlete": { "shortName": "L. Trossard", "displayName": "Leandro Trossard" }, "position": { "abbreviation": "F" } }
            ]
          }]
        }"#;
        let lineups = parse_lineups(
            &Competition::premier_league(),
            "500",
            "Last Match Line-ups",
            summary,
        )
        .unwrap()
        .expect("lineups");
        assert_eq!(lineups.teams.len(), 1);
        assert_eq!(lineups.teams[0].formation, "4-3-3");
        assert_eq!(lineups.teams[0].starters.len(), 1);
        assert_eq!(lineups.teams[0].substitutes.len(), 1);
    }

    #[test]
    fn groups_upcoming_fixtures_by_comp_sorted_filtered_and_capped_at_three() {
        let now = 1_700_000_000;
        let mk = |id: &str, comp: Competition, kickoff_unix: i64| UpcomingFixture {
            event_id: id.to_string(),
            competition: comp,
            kickoff_unix,
            home_team: "Arsenal".to_string(),
            away_team: format!("Opp {id}"),
        };

        let pl = Competition::premier_league();
        let ucl = Competition::champions_league();
        let fa = Competition::new("eng.fa");
        let efl = Competition::new("eng.league_cup");

        let batches = vec![
            (
                pl.slug().to_string(),
                vec![
                    mk("old", pl.clone(), now - 7_201),
                    mk("f4", pl.clone(), now + 40_000),
                    mk("f2", pl.clone(), now + 20_000),
                    mk("f1", pl.clone(), now - 3_600),
                    mk("f3", pl.clone(), now + 30_000),
                ],
            ),
            (
                ucl.slug().to_string(),
                vec![
                    mk("u2", ucl.clone(), now + 50_000),
                    mk("u1", ucl.clone(), now + 10_000),
                ],
            ),
            (
                fa.slug().to_string(),
                vec![mk("expired", fa.clone(), now - 10_000)],
            ),
            (efl.slug().to_string(), vec![]),
        ];

        let grouped = upcoming_fixtures_by_comp(batches, now, 3);

        assert_eq!(grouped.len(), 2);
        assert!(!grouped.contains_key("eng.fa"));
        assert!(!grouped.contains_key("eng.league_cup"));

        let pl_ids: Vec<&str> = grouped["eng.1"].iter().map(|f| f.event_id.as_str()).collect();
        assert_eq!(pl_ids, vec!["f1", "f2", "f3"]);

        let ucl_ids: Vec<&str> = grouped["uefa.champions"]
            .iter()
            .map(|f| f.event_id.as_str())
            .collect();
        assert_eq!(ucl_ids, vec!["u1", "u2"]);
    }

    #[test]
    fn resolves_fixture_venue_and_opponent() {
        let terms = vec!["Arsenal".to_string(), "ARS".to_string()];

        let home_fixture = UpcomingFixture {
            event_id: "1".into(),
            competition: Competition::premier_league(),
            kickoff_unix: 100,
            home_team: "Arsenal FC".into(),
            away_team: "Chelsea".into(),
        };
        assert_eq!(
            fixture_opponent_venue(&home_fixture, &terms),
            (Some("H"), "Chelsea".to_string())
        );

        let away_fixture = UpcomingFixture {
            event_id: "2".into(),
            competition: Competition::premier_league(),
            kickoff_unix: 200,
            home_team: "Liverpool".into(),
            away_team: "arsenal".into(),
        };
        assert_eq!(
            fixture_opponent_venue(&away_fixture, &terms),
            (Some("A"), "Liverpool".to_string())
        );

        let neither_fixture = UpcomingFixture {
            event_id: "3".into(),
            competition: Competition::premier_league(),
            kickoff_unix: 300,
            home_team: "Chelsea".into(),
            away_team: "Liverpool".into(),
        };
        assert_eq!(
            fixture_opponent_venue(&neither_fixture, &terms),
            (None, "Chelsea vs Liverpool".to_string())
        );

        let both_fixture = UpcomingFixture {
            event_id: "4".into(),
            competition: Competition::premier_league(),
            kickoff_unix: 400,
            home_team: "Arsenal".into(),
            away_team: "Arsenal U21".into(),
        };
        assert_eq!(
            fixture_opponent_venue(&both_fixture, &terms),
            (None, "Arsenal vs Arsenal U21".to_string())
        );
    }

    #[test]
    fn matchday_info_deserializes_without_upcoming_by_comp() {
        let legacy_json = r#"{
            "live": null,
            "next_fixture": null,
            "recent_form": [],
            "lineups": null,
            "rival_matches": []
        }"#;
        let parsed: MatchdayInfo = serde_json::from_str(legacy_json).expect("legacy json");
        assert!(parsed.upcoming_by_comp.is_empty());
    }
}
