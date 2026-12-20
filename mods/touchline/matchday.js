// ESPN live scoreboard, team schedule (next fixture + recent form), and match line-ups.

const COMP_TAGS = {
  "eng.1": "PL",
  "uefa.champions": "UCL",
  "uefa.europa": "UEL",
  "uefa.europa.conf": "UECL",
  "eng.fa": "FAC",
  "eng.league_cup": "EFL",
  "eng.w.1": "WSL",
  "esp.1": "LAL",
  "ita.1": "SA",
  "ger.1": "BUN",
  "fra.1": "L1",
};

const compTag = (slug) => COMP_TAGS[slug] ?? String(slug).toUpperCase();
const scoreboardUrl = (slug) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${slug}/scoreboard`;
const scheduleUrl = (slug, teamId, upcoming) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${slug}/teams/${teamId}/schedule${upcoming ? "?fixture=true" : ""}`;
const summaryUrl = (slug, eventId) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${slug}/summary?event=${eventId}`;

function parseScore(val) {
  if (typeof val === "number") return Math.max(0, Math.round(val));
  if (typeof val === "string") {
    const n = parseInt(val.trim(), 10);
    return Number.isFinite(n) ? n : 0;
  }
  if (val && typeof val === "object") {
    if (typeof val.value === "number") return Math.max(0, Math.round(val.value));
    const n = parseInt(String(val.displayValue ?? "").trim(), 10);
    return Number.isFinite(n) ? n : 0;
  }
  return 0;
}

function teamLabel(team) {
  return team?.shortDisplayName || team?.displayName || "Unknown";
}

function competitorMatches(c, teamId, teamName) {
  if (teamId && String(c?.team?.id ?? "") === String(teamId)) return true;
  const q = String(teamName ?? "").trim().toLowerCase();
  if (!q) return false;
  return (
    String(c?.team?.displayName ?? "").toLowerCase() === q ||
    String(c?.team?.shortDisplayName ?? "").toLowerCase() === q
  );
}

export function parseLiveMatch(comp, json, teamId, teamName) {
  for (const ev of json?.events ?? []) {
    const c = ev?.competitions?.[0];
    if (c?.status?.type?.state !== "in") continue;
    const comps = c.competitors ?? [];
    if (!comps.some((item) => competitorMatches(item, teamId, teamName))) continue;
    const home = comps.find((x) => x.homeAway === "home");
    const away = comps.find((x) => x.homeAway === "away");
    if (!home || !away) continue;
    const events = (c.details ?? [])
      .filter((d) => d.scoringPlay || d.redCard)
      .map((d) => {
        const a = d.athletesInvolved?.[0];
        const player = a?.shortName || a?.displayName || "";
        if (!player) return null;
        return {
          minute: d.clock?.displayValue ?? "",
          player,
          isRedCard: Boolean(d.redCard),
        };
      })
      .filter(Boolean);
    return {
      eventId: String(ev.id ?? ""),
      competition: comp,
      clock: c.status.type.shortDetail ?? "LIVE",
      homeTeam: teamLabel(home.team),
      awayTeam: teamLabel(away.team),
      homeScore: parseScore(home.score),
      awayScore: parseScore(away.score),
      events,
    };
  }
  return null;
}

export function parseCompletedSchedule(comp, json, teamId, teamName) {
  const out = [];
  for (const ev of json?.events ?? []) {
    const ts = Date.parse(ev.date);
    if (!Number.isFinite(ts)) continue;
    const c = ev?.competitions?.[0];
    if (c?.status?.type?.state !== "post") continue;
    const comps = c.competitors ?? [];
    const club = comps.find((x) => competitorMatches(x, teamId, teamName));
    const opp = comps.find((x) => !competitorMatches(x, teamId, teamName));
    if (!club || !opp) continue;
    const teamScore = parseScore(club.score);
    const opponentScore = parseScore(opp.score);
    const result = teamScore > opponentScore ? "W" : teamScore === opponentScore ? "D" : "L";
    out.push({
      eventId: String(ev.id ?? ""),
      competition: comp,
      dateUnix: Math.floor(ts / 1000),
      opponent: teamLabel(opp.team),
      teamScore,
      opponentScore,
      result,
    });
  }
  return out;
}

export function parseUpcomingSchedule(comp, json) {
  const out = [];
  for (const ev of json?.events ?? []) {
    const ts = Date.parse(ev.date);
    if (!Number.isFinite(ts)) continue;
    const c = ev?.competitions?.[0];
    if (c?.status?.type?.state !== "pre") continue;
    const comps = c.competitors ?? [];
    const home = comps.find((x) => x.homeAway === "home");
    const away = comps.find((x) => x.homeAway === "away");
    if (!home || !away) continue;
    out.push({
      eventId: String(ev.id ?? ""),
      competition: comp,
      kickoffUnix: Math.floor(ts / 1000),
      homeTeam: teamLabel(home.team),
      awayTeam: teamLabel(away.team),
    });
  }
  return out;
}

export function parseLineups(comp, eventId, label, json) {
  const teams = (json?.rosters ?? [])
    .map((r) => {
      const toPlayer = (e) => ({
        jersey: String(e.jersey ?? ""),
        name: e.athlete?.shortName || e.athlete?.displayName || "",
        position: e.position?.abbreviation ?? "",
      });
      const entries = r.roster ?? [];
      return {
        teamId: String(r.team?.id ?? ""),
        teamName: teamLabel(r.team),
        homeAway: r.homeAway ?? "",
        formation: r.formation ?? "",
        starters: entries.filter((e) => e.starter).map(toPlayer),
        substitutes: entries.filter((e) => !e.starter).map(toPlayer),
      };
    })
    .filter((t) => t.starters.length > 0);
  return teams.length > 0 ? { eventId, competition: comp, label, teams } : null;
}

export function formatCountdown(kickoffUnix, nowUnix = Math.floor(Date.now() / 1000)) {
  const diff = kickoffUnix - nowUnix;
  if (diff <= 0) return "soon";
  if (diff < 3600) return `in ${Math.max(1, Math.floor(diff / 60))}m`;
  if (diff < 86400) return `in ${Math.floor(diff / 3600)}h`;
  return `in ${Math.floor(diff / 86400)}d`;
}

export function formatKickoff(kickoffUnix) {
  try {
    const d = new Date(kickoffUnix * 1000);
    return d.toLocaleString(undefined, {
      weekday: "short",
      day: "numeric",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return "";
  }
}

export function parseRivalMatches(comp, json, rivals = []) {
  const out = [];
  for (const rival of (rivals ?? []).slice(0, 2)) {
    const q = String(rival ?? "").trim().toLowerCase();
    if (!q) continue;
    for (const ev of json?.events ?? []) {
      const c = ev?.competitions?.[0];
      const comps = c?.competitors ?? [];
      const matched = comps.some((item) => {
        const disp = String(item?.team?.displayName ?? "").toLowerCase();
        const short = String(item?.team?.shortDisplayName ?? "").toLowerCase();
        return disp === q || short === q || disp.includes(q) || (short && q.includes(short));
      });
      if (!matched) continue;
      const home = comps.find((x) => x.homeAway === "home");
      const away = comps.find((x) => x.homeAway === "away");
      if (!home || !away) continue;
      out.push({
        rivalName: rival,
        competition: comp,
        isLive: c?.status?.type?.state === "in",
        status: c?.status?.type?.shortDetail ?? "",
        homeTeam: teamLabel(home.team),
        awayTeam: teamLabel(away.team),
        homeScore: parseScore(home.score),
        awayScore: parseScore(away.score),
      });
      break;
    }
  }
  return out;
}

export function groupUpcomingByComp(
  batchesBySlug,
  nowUnix = Math.floor(Date.now() / 1000),
  perCompLimit = 3
) {
  const out = {};
  for (const [slug, fixtures] of batchesBySlug ?? []) {
    const upcoming = (fixtures ?? [])
      .filter((f) => f.kickoffUnix >= nowUnix - 7200)
      .sort((a, b) => a.kickoffUnix - b.kickoffUnix)
      .slice(0, perCompLimit);
    if (upcoming.length > 0) out[slug] = upcoming;
  }
  return out;
}

export function fixtureVenueAndOpponent(fixture, teamName, teamTerms = []) {
  const home = String(fixture?.homeTeam ?? "");
  const away = String(fixture?.awayTeam ?? "");
  const terms = [teamName, ...(teamTerms ?? [])]
    .map((t) => String(t ?? "").trim().toLowerCase())
    .filter(Boolean);
  const matches = (label) => {
    const l = label.trim().toLowerCase();
    if (!l) return false;
    return terms.some((t) => l === t || l.includes(t) || t.includes(l));
  };
  const homeMatch = matches(home);
  const awayMatch = matches(away);
  if (homeMatch && !awayMatch) return { venue: "H", opponent: away };
  if (awayMatch && !homeMatch) return { venue: "A", opponent: home };
  return { venue: null, opponent: `${home} vs ${away}` };
}

export async function fetchMatchday(
  teamId,
  teamName,
  competitions = ["eng.1", "uefa.champions"],
  rivals = []
) {
  const comps = competitions.length ? competitions : ["eng.1", "uefa.champions"];
  const safeJson = async (url) => {
    try {
      const res = await fetch(url);
      if (!res.ok) return null;
      return await res.json();
    } catch {
      return null;
    }
  };

  const [scoreboards, completedBatches, upcomingBatches] = await Promise.all([
    Promise.all(
      comps.map(async (slug) => {
        const j = await safeJson(scoreboardUrl(slug));
        return j ? [compTag(slug), j] : null;
      })
    ),
    Promise.all(
      comps.map(async (slug) => {
        if (!teamId) return [];
        const j = await safeJson(scheduleUrl(slug, teamId, false));
        return j ? parseCompletedSchedule(compTag(slug), j, teamId, teamName) : [];
      })
    ),
    Promise.all(
      comps.map(async (slug) => {
        if (!teamId) return [slug, []];
        const j = await safeJson(scheduleUrl(slug, teamId, true));
        return [slug, j ? parseUpcomingSchedule(compTag(slug), j) : []];
      })
    ),
  ]);

  const validBoards = scoreboards.filter(Boolean);
  const live =
    validBoards
      .map(([tag, j]) => parseLiveMatch(tag, j, teamId, teamName))
      .find(Boolean) ?? null;

  const seenRivals = new Set();
  const rivalMatches = validBoards
    .flatMap(([tag, j]) => parseRivalMatches(tag, j, rivals))
    .filter((rm) => {
      const k = rm.rivalName.toLowerCase();
      if (seenRivals.has(k)) return false;
      seenRivals.add(k);
      return true;
    })
    .slice(0, 2);
  const recentForm = completedBatches
    .flat()
    .sort((a, b) => b.dateUnix - a.dateUnix)
    .slice(0, 5);
  const now = Math.floor(Date.now() / 1000);
  const upcomingByComp = groupUpcomingByComp(upcomingBatches, now, 3);
  const nextFixture =
    Object.values(upcomingByComp)
      .flat()
      .sort((a, b) => a.kickoffUnix - b.kickoffUnix)[0] ?? null;

  const tagToSlug = (tag) =>
    comps.find((s) => compTag(s) === tag) ?? comps[0];

  const candidates = [];
  if (live) candidates.push([tagToSlug(live.competition), live.competition, live.eventId, "Live Line-ups"]);
  if (nextFixture) candidates.push([tagToSlug(nextFixture.competition), nextFixture.competition, nextFixture.eventId, "Upcoming Line-ups"]);
  if (recentForm[0]) candidates.push([tagToSlug(recentForm[0].competition), recentForm[0].competition, recentForm[0].eventId, "Last Match Line-ups"]);

  let lineups = null;
  for (const [slug, tag, evId, label] of candidates) {
    const j = await safeJson(summaryUrl(slug, evId));
    const parsed = j ? parseLineups(tag, evId, label, j) : null;
    if (parsed) {
      lineups = parsed;
      break;
    }
  }

  return { live, nextFixture, upcomingByComp, recentForm, lineups, rivalMatches };
}
