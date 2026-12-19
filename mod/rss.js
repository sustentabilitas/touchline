// Zero-dependency RSS 2.0 & Atom XML parser + team filter + deduplicator.

const ENTITIES = {
  "&amp;": "&",
  "&lt;": "<",
  "&gt;": ">",
  "&quot;": '"',
  "&#39;": "'",
  "&apos;": "'",
  "&nbsp;": " ",
};

function decodeEntities(str) {
  return String(str ?? "")
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1")
    .replace(/&(?:amp|lt|gt|quot|#39|apos|nbsp);/g, (m) => ENTITIES[m] ?? m)
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)))
    .replace(/&#x([0-9a-fA-F]+);/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
}

function stripHtml(str) {
  return decodeEntities(str).replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
}

function tagText(block, tag) {
  const re = new RegExp(`<${tag}(?:\\s[^>]*)?>([\\s\\S]*?)<\\/${tag}>`, "i");
  const m = re.exec(block);
  return m ? m[1] : "";
}

function atomLink(block) {
  const alt =
    /<link[^>]*rel=["']alternate["'][^>]*href=["']([^"']+)["'][^>]*\/?>/i.exec(block) ||
    /<link[^>]*href=["']([^"']+)["'][^>]*rel=["']alternate["'][^>]*\/?>/i.exec(block);
  if (alt) return decodeEntities(alt[1]);
  const any = /<link[^>]*href=["']([^"']+)["'][^>]*\/?>/i.exec(block);
  return any ? decodeEntities(any[1]) : "";
}

function hashId(input) {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(16).padStart(8, "0");
}

function normalizeUrl(url) {
  return String(url ?? "").trim().split("#")[0].replace(/\/+$/, "").toLowerCase();
}

export function matchesTeamTerms(title, summary, terms) {
  const hay = `${title} ${summary}`.toLowerCase();
  return terms
    .map((t) => String(t ?? "").trim().toLowerCase())
    .filter(Boolean)
    .some((t) => hay.includes(t));
}

export function parseFeedXml(sourceName, xml, filterByTeam, teamTerms) {
  const articles = [];
  const itemRe = /<item(?:\s[^>]*)?>([\s\S]*?)<\/item>/gi;
  let m;
  while ((m = itemRe.exec(xml)) !== null) {
    const block = m[1];
    const title = stripHtml(tagText(block, "title"));
    if (!title) continue;
    const url = decodeEntities(tagText(block, "link")).trim();
    const summary = stripHtml(tagText(block, "description"));
    if (filterByTeam && !matchesTeamTerms(title, summary, teamTerms)) continue;
    const pubRaw = tagText(block, "pubDate") || tagText(block, "dc:date");
    const parsed = pubRaw ? Date.parse(pubRaw.trim()) : NaN;
    const publishedUnix = Number.isFinite(parsed) ? Math.floor(parsed / 1000) : null;
    const id = hashId(normalizeUrl(url) || title.toLowerCase());
    articles.push({ id, title, url, source: sourceName, summary, publishedUnix });
  }

  if (articles.length === 0) {
    const entryRe = /<entry(?:\s[^>]*)?>([\s\S]*?)<\/entry>/gi;
    while ((m = entryRe.exec(xml)) !== null) {
      const block = m[1];
      const title = stripHtml(tagText(block, "title"));
      if (!title) continue;
      const url = atomLink(block);
      const summary = stripHtml(tagText(block, "summary") || tagText(block, "content"));
      if (filterByTeam && !matchesTeamTerms(title, summary, teamTerms)) continue;
      const pubRaw = tagText(block, "published") || tagText(block, "updated");
      const parsed = pubRaw ? Date.parse(pubRaw.trim()) : NaN;
      const publishedUnix = Number.isFinite(parsed) ? Math.floor(parsed / 1000) : null;
      const id = hashId(normalizeUrl(url) || title.toLowerCase());
      articles.push({ id, title, url, source: sourceName, summary, publishedUnix });
    }
  }

  return articles;
}

export function mergeAndSortArticles(batches) {
  const seenIds = new Set();
  const seenTitles = new Set();
  const out = [];
  for (const batch of batches) {
    for (const a of batch) {
      const normTitle = a.title.trim().toLowerCase();
      if (!seenIds.has(a.id) && !seenTitles.has(normTitle)) {
        seenIds.add(a.id);
        seenTitles.add(normTitle);
        out.push(a);
      }
    }
  }
  out.sort((a, b) => (b.publishedUnix ?? 0) - (a.publishedUnix ?? 0) || a.title.localeCompare(b.title));
  return out;
}

export function relativeAge(publishedUnix, nowUnix = Math.floor(Date.now() / 1000)) {
  if (!publishedUnix) return "";
  const diff = Math.max(0, nowUnix - publishedUnix);
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}
