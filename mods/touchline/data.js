import { parseFeedXml, mergeAndSortArticles } from "./rss.js";
import { fetchMatchday } from "./matchday.js";
import { fetchClubStats } from "./stats.js";

export const PL_URL = "https://site.api.espn.com/apis/v2/sports/soccer/eng.1/standings";
export const UCL_URL = "https://site.api.espn.com/apis/v2/sports/soccer/uefa.champions/standings";

export const DEFAULT_COMPETITIONS = ["eng.1", "uefa.champions"];

const COMP_META = {
  "eng.1": { title: "Premier League", tag: "PL", hasStandings: true },
  "uefa.champions": { title: "Champions League", tag: "UCL", hasStandings: true },
  "uefa.europa": { title: "Europa League", tag: "UEL", hasStandings: true },
  "uefa.europa.conf": { title: "Conference League", tag: "UECL", hasStandings: true },
  "eng.fa": { title: "FA Cup", tag: "FAC", hasStandings: false },
  "eng.league_cup": { title: "Carabao Cup", tag: "EFL", hasStandings: false },
  "eng.w.1": { title: "Women's Super League", tag: "WSL", hasStandings: true },
  "esp.1": { title: "La Liga", tag: "LAL", hasStandings: true },
  "ita.1": { title: "Serie A", tag: "SA", hasStandings: true },
  "ger.1": { title: "Bundesliga", tag: "BUN", hasStandings: true },
  "fra.1": { title: "Ligue 1", tag: "L1", hasStandings: true },
};

export function competitionMeta(slug) {
  const s = String(slug ?? "").trim().toLowerCase();
  return COMP_META[s] ?? { title: s, tag: s.toUpperCase(), hasStandings: true };
}

export function standingsUrl(slug) {
  return `https://site.api.espn.com/apis/v2/sports/soccer/${slug}/standings`;
}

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
        teamId: String(team.id ?? ""),
        logoUrl: String(team.logos?.[0]?.href ?? ""),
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

export const DEFAULT_HIGHLIGHT_KEYWORDS = ["injury", "lineup", "transfer", "confirmed"];

export function loadConfig() {
  try {
    const raw = localStorage.getItem(CONFIG_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      return {
        team: parsed.team || "Arsenal",
        useDefaultFeeds: parsed.useDefaultFeeds ?? true,
        alertsEnabled: parsed.alertsEnabled ?? true,
        competitions:
          Array.isArray(parsed.competitions) && parsed.competitions.length
            ? parsed.competitions
            : [...DEFAULT_COMPETITIONS],
        rivals: Array.isArray(parsed.rivals) ? parsed.rivals.slice(0, 2) : [],
        highlightKeywords: Array.isArray(parsed.highlightKeywords)
          ? parsed.highlightKeywords
          : [...DEFAULT_HIGHLIGHT_KEYWORDS],
        muteKeywords: Array.isArray(parsed.muteKeywords) ? parsed.muteKeywords : [],
        customFeeds: Array.isArray(parsed.customFeeds) ? parsed.customFeeds : [],
      };
    }
  } catch {}
  return {
    team: "Arsenal",
    useDefaultFeeds: true,
    alertsEnabled: true,
    competitions: [...DEFAULT_COMPETITIONS],
    rivals: [],
    highlightKeywords: [...DEFAULT_HIGHLIGHT_KEYWORDS],
    muteKeywords: [],
    customFeeds: [],
  };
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
  return { tables: {}, matchday: null, stats: null, articles: [], lastUpdated: null };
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

export async function fetchAllData(config, existingTables = {}) {
  const warnings = [];
  const competitions =
    Array.isArray(config.competitions) && config.competitions.length
      ? config.competitions
      : DEFAULT_COMPETITIONS;
  const tableSlugs = competitions.filter((s) => competitionMeta(s).hasStandings);

  const fetchedEntries = await Promise.all(
    tableSlugs.map(async (slug) => {
      const meta = competitionMeta(slug);
      try {
        const res = await fetch(standingsUrl(slug));
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return [slug, parseEspnStandings(meta.tag, await res.json())];
      } catch {
        warnings.push(`${meta.tag} failed`);
        return [slug, existingTables?.[slug] ?? null];
      }
    })
  );

  const tables = { ...existingTables };
  for (const [slug, table] of fetchedEntries) {
    if (table) tables[slug] = table;
  }

  const terms = [config.team];
  let teamId = "";
  let logoUrl = "";
  for (const slug of tableSlugs) {
    const t = tables[slug];
    const idx = findTeamIndex(t, config.team);
    if (idx !== -1) {
      const r = t.rows[idx];
      if (!teamId && r.teamId) teamId = r.teamId;
      if (!logoUrl && r.logoUrl) logoUrl = r.logoUrl;
      if (!terms.some((x) => x.toLowerCase() === r.shortName.toLowerCase())) terms.push(r.shortName);
      if (!terms.some((x) => x.toLowerCase() === r.name.toLowerCase())) terms.push(r.name);
    }
  }

  const feeds = [
    ...(config.useDefaultFeeds ? defaultFeedsForTeam(config.team) : []),
    ...(config.customFeeds ?? []),
  ];

  const [batches, matchday] = await Promise.all([
    Promise.all(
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
    ),
    fetchMatchday(teamId, config.team, competitions, config.rivals ?? []),
  ]);

  const primarySlug = tableSlugs[0] ?? "eng.1";
  const nextSlug = matchday?.nextFixture
    ? competitions.find((s) => competitionMeta(s).tag === matchday.nextFixture.competition) ?? primarySlug
    : null;
  const stats = await fetchClubStats(
    primarySlug,
    teamId,
    nextSlug,
    matchday?.nextFixture?.eventId ?? null
  );

  const articles = mergeAndSortArticles(batches);
  return {
    tables,
    matchday,
    stats,
    teamId,
    logoUrl,
    articles,
    warnings,
    lastUpdated: Math.floor(Date.now() / 1000),
  };
}
