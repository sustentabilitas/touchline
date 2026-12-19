import { parseFeedXml, mergeAndSortArticles } from "./rss.js";
import { fetchMatchday } from "./matchday.js";

export const PL_URL = "https://site.api.espn.com/apis/v2/sports/soccer/eng.1/standings";
export const UCL_URL = "https://site.api.espn.com/apis/v2/sports/soccer/uefa.champions/standings";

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

export function loadConfig() {
  try {
    const raw = localStorage.getItem(CONFIG_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      return {
        team: parsed.team || "Arsenal",
        useDefaultFeeds: parsed.useDefaultFeeds ?? true,
        alertsEnabled: parsed.alertsEnabled ?? true,
        customFeeds: Array.isArray(parsed.customFeeds) ? parsed.customFeeds : [],
      };
    }
  } catch {}
  return { team: "Arsenal", useDefaultFeeds: true, alertsEnabled: true, customFeeds: [] };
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
  return { pl: null, ucl: null, matchday: null, articles: [], lastUpdated: null };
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

export async function fetchAllData(config, existingPl, existingUcl) {
  const warnings = [];
  const fetchTable = async (comp, url) => {
    try {
      const res = await fetch(url);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return parseEspnStandings(comp, await res.json());
    } catch {
      warnings.push(`${comp} failed`);
      return null;
    }
  };

  const [pl, ucl] = await Promise.all([
    fetchTable("PL", PL_URL),
    fetchTable("UCL", UCL_URL),
  ]);

  const effectivePl = pl ?? existingPl;
  const effectiveUcl = ucl ?? existingUcl;
  const terms = [config.team];
  let teamId = "";
  let logoUrl = "";
  for (const t of [effectivePl, effectiveUcl]) {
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
    fetchMatchday(teamId, config.team),
  ]);

  const articles = mergeAndSortArticles(batches);
  return {
    pl: effectivePl,
    ucl: effectiveUcl,
    matchday,
    teamId,
    logoUrl,
    articles,
    warnings,
    lastUpdated: Math.floor(Date.now() / 1000),
  };
}
