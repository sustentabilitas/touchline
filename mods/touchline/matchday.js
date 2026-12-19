// ESPN live scoreboard, team schedule (next fixture + recent form), and match line-ups.

const SLUGS = { PL: "eng.1", UCL: "uefa.champions" };

const scoreboardUrl = (comp) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${SLUGS[comp]}/scoreboard`;
const scheduleUrl = (comp, teamId, upcoming) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${SLUGS[comp]}/teams/${teamId}/schedule${upcoming ? "?fixture=true" : ""}`;
const summaryUrl = (comp, eventId) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${SLUGS[comp]}/summary?event=${eventId}`;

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

export async function fetchMatchday(teamId, teamName) {
  const comps = ["PL", "UCL"];
  const safeJson = async (url) => {
    try {
      const res = await fetch(url);
      if (!res.ok) return null;
      return await res.json();
    } catch {
      return null;
    }
  };

  const [lives, completedBatches, upcomingBatches] = await Promise.all([
    Promise.all(
      comps.map(async (c) => {
        const j = await safeJson(scoreboardUrl(c));
        return j ? parseLiveMatch(c, j, teamId, teamName) : null;
      })
    ),
    Promise.all(
      comps.map(async (c) => {
        if (!teamId) return [];
        const j = await safeJson(scheduleUrl(c, teamId, false));
        return j ? parseCompletedSchedule(c, j, teamId, teamName) : [];
      })
    ),
    Promise.all(
      comps.map(async (c) => {
        if (!teamId) return [];
        const j = await safeJson(scheduleUrl(c, teamId, true));
        return j ? parseUpcomingSchedule(c, j) : [];
      })
    ),
  ]);

  const live = lives.find(Boolean) ?? null;
  const recentForm = completedBatches
    .flat()
    .sort((a, b) => b.dateUnix - a.dateUnix)
    .slice(0, 5);
  const now = Math.floor(Date.now() / 1000);
  const nextFixture =
    upcomingBatches
      .flat()
      .filter((f) => f.kickoffUnix >= now - 7200)
      .sort((a, b) => a.kickoffUnix - b.kickoffUnix)[0] ?? null;

  const candidates = [];
  if (live) candidates.push([live.competition, live.eventId, "Live Line-ups"]);
  if (nextFixture) candidates.push([nextFixture.competition, nextFixture.eventId, "Upcoming Line-ups"]);
  if (recentForm[0]) candidates.push([recentForm[0].competition, recentForm[0].eventId, "Last Match Line-ups"]);

  let lineups = null;
  for (const [comp, evId, label] of candidates) {
    const j = await safeJson(summaryUrl(comp, evId));
    const parsed = j ? parseLineups(comp, evId, label, j) : null;
    if (parsed) {
      lineups = parsed;
      break;
    }
  }

  return { live, nextFixture, recentForm, lineups };
}
