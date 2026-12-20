// Club roster leaders (top scorers & top assisters) + upcoming opponent head-to-head.

const rosterUrl = (slug, teamId) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${slug}/teams/${teamId}/roster`;
const summaryUrl = (slug, eventId) =>
  `https://site.api.espn.com/apis/site/v2/sports/soccer/${slug}/summary?event=${eventId}`;

export function parseRosterLeaders(json) {
  const players = (json?.athletes ?? [])
    .filter((a) => String(a?.displayName ?? "").trim())
    .map((a) => {
      let appearances = 0;
      let goals = 0;
      let assists = 0;
      for (const cat of a?.statistics?.splits?.categories ?? []) {
        for (const s of cat?.stats ?? []) {
          const val = Math.max(0, Math.round(Number(s?.value ?? 0)));
          if (s.name === "appearances") appearances = val;
          else if (s.name === "totalGoals") goals = val;
          else if (s.name === "goalAssists") assists = val;
        }
      }
      return {
        name: a.displayName,
        jersey: String(a.jersey ?? ""),
        position: a?.position?.abbreviation ?? "",
        appearances,
        goals,
        assists,
      };
    });

  const topScorers = players
    .filter((p) => p.goals > 0)
    .sort((a, b) => b.goals - a.goals || b.assists - a.assists || a.appearances - b.appearances)
    .slice(0, 6);

  const topAssisters = players
    .filter((p) => p.assists > 0)
    .sort((a, b) => b.assists - a.assists || b.goals - a.goals || a.appearances - b.appearances)
    .slice(0, 6);

  return { topScorers, topAssisters };
}

export function parseHeadToHead(json) {
  const series = (json?.seasonseries ?? []).find(
    (s) => s?.type === "head-to-head" || (s?.events?.length ?? 0) > 0
  );
  if (!series) return null;
  const matches = (series.events ?? [])
    .filter((e) => e.status === "post" || (e.competitors ?? []).some((c) => c.score != null))
    .slice(0, 5)
    .map((e) => {
      const home = (e.competitors ?? []).find((c) => c.homeAway === "home");
      const away = (e.competitors ?? []).find((c) => c.homeAway === "away");
      if (!home || !away) return null;
      const d = new Date(e.date);
      const date = Number.isFinite(d.getTime())
        ? d.toLocaleDateString(undefined, { day: "2-digit", month: "short", year: "numeric" })
        : String(e.date ?? "").slice(0, 10);
      return {
        date,
        homeTeam: home.team?.shortDisplayName || home.team?.displayName || "Home",
        awayTeam: away.team?.shortDisplayName || away.team?.displayName || "Away",
        homeScore: parseInt(String(home.score ?? "0"), 10) || 0,
        awayScore: parseInt(String(away.score ?? "0"), 10) || 0,
      };
    })
    .filter(Boolean);

  return {
    title: series.title ?? "Head-to-Head",
    summary: series.summary ?? "",
    matches,
  };
}

export async function fetchClubStats(primarySlug, teamId, nextSlug, nextEventId) {
  const safeJson = async (url) => {
    try {
      const res = await fetch(url);
      if (!res.ok) return null;
      return await res.json();
    } catch {
      return null;
    }
  };

  const [rosterJson, summaryJson] = await Promise.all([
    teamId ? safeJson(rosterUrl(primarySlug, teamId)) : Promise.resolve(null),
    nextSlug && nextEventId ? safeJson(summaryUrl(nextSlug, nextEventId)) : Promise.resolve(null),
  ]);

  const { topScorers, topAssisters } = rosterJson
    ? parseRosterLeaders(rosterJson)
    : { topScorers: [], topAssisters: [] };
  const headToHead = summaryJson ? parseHeadToHead(summaryJson) : null;

  return { topScorers, topAssisters, headToHead };
}
