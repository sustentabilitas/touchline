// Zero-dependency RSS 2.0 & Atom XML parser + team filter + deduplicator.

const ENTITIES = {
  "&amp;": "&",
  "&lt;": "<",
  "&gt;": ">",
  "&quot;": '"',
  "&#39;": "'",
  "&apos;": "'",
  "&nbsp;": " ",
  "&rsquo;": "'",
  "&lsquo;": "'",
  "&rdquo;": '"',
  "&ldquo;": '"',
  "&mdash;": "—",
  "&ndash;": "–",
  "&hellip;": "…",
};

function decodeEntities(str) {
  return String(str ?? "")
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1")
    .replace(
      /&(?:amp|lt|gt|quot|#39|apos|nbsp|rsquo|lsquo|rdquo|ldquo|mdash|ndash|hellip);/g,
      (m) => ENTITIES[m] ?? m
    )
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)))
    .replace(/&#x([0-9a-fA-F]+);/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
}

function excerpt(text, maxChars = 240) {
  const trimmed = String(text ?? "").trim();
  if (trimmed.length <= maxChars) return trimmed;
  const slice = trimmed.slice(0, maxChars);
  const sentenceEnd = Math.max(slice.lastIndexOf("."), slice.lastIndexOf("!"), slice.lastIndexOf("?"));
  if (sentenceEnd > maxChars / 2) return slice.slice(0, sentenceEnd + 1).trim();
  const wordEnd = slice.lastIndexOf(" ");
  if (wordEnd > maxChars / 2) return `${slice.slice(0, wordEnd).replace(/[,;:\-\s]+$/, "")}…`;
  return `${slice.trimEnd()}…`;
}

function splitGoogleNewsSource(sourceName, title) {
  if (sourceName === "Google News") {
    const idx = title.lastIndexOf(" - ");
    if (idx > 0) {
      const headline = title.slice(0, idx).trim();
      const publisher = title.slice(idx + 3).trim();
      if (headline && publisher && publisher.length <= 40) {
        return { source: publisher, title: headline };
      }
    }
  }
  return { source: sourceName, title };
}

function buildSummary(title, ...rawCandidates) {
  const normTitle = title.trim().toLowerCase().replace(/\s+/g, " ");
  for (const raw of rawCandidates) {
    const cleaned = stripHtml(raw);
    if (!cleaned) continue;
    const normClean = cleaned.toLowerCase();
    if (
      normClean === normTitle ||
      (normClean.startsWith(normTitle) && normClean.length <= normTitle.length + 45)
    ) {
      continue;
    }
    const body = normClean.startsWith(normTitle)
      ? cleaned.slice(title.length).replace(/^[\s\-:—–.]+/, "")
      : cleaned;
    if (body) return excerpt(body, 240);
  }
  return "";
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
    const cleanedTitle = stripHtml(tagText(block, "title"));
    if (!cleanedTitle) continue;
    const { source, title } = splitGoogleNewsSource(sourceName, cleanedTitle);
    const url = decodeEntities(tagText(block, "link")).trim();
    const summary = buildSummary(
      title,
      tagText(block, "description"),
      tagText(block, "content:encoded")
    );
    if (filterByTeam && !matchesTeamTerms(title, summary, teamTerms)) continue;
    const pubRaw = tagText(block, "pubDate") || tagText(block, "dc:date");
    const parsed = pubRaw ? Date.parse(pubRaw.trim()) : NaN;
    const publishedUnix = Number.isFinite(parsed) ? Math.floor(parsed / 1000) : null;
    const id = hashId(normalizeUrl(url) || title.toLowerCase());
    articles.push({ id, title, url, source, summary, publishedUnix });
  }

  if (articles.length === 0) {
    const entryRe = /<entry(?:\s[^>]*)?>([\s\S]*?)<\/entry>/gi;
    while ((m = entryRe.exec(xml)) !== null) {
      const block = m[1];
      const cleanedTitle = stripHtml(tagText(block, "title"));
      if (!cleanedTitle) continue;
      const { source, title } = splitGoogleNewsSource(sourceName, cleanedTitle);
      const url = atomLink(block);
      const summary = buildSummary(
        title,
        tagText(block, "summary"),
        tagText(block, "content")
      );
      if (filterByTeam && !matchesTeamTerms(title, summary, teamTerms)) continue;
      const pubRaw = tagText(block, "published") || tagText(block, "updated");
      const parsed = pubRaw ? Date.parse(pubRaw.trim()) : NaN;
      const publishedUnix = Number.isFinite(parsed) ? Math.floor(parsed / 1000) : null;
      const id = hashId(normalizeUrl(url) || title.toLowerCase());
      articles.push({ id, title, url, source, summary, publishedUnix });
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

export function matchesKeywords(article, keywords) {
  const list = (keywords ?? [])
    .map((k) => String(k ?? "").trim().toLowerCase())
    .filter(Boolean);
  if (!list.length) return false;
  const hay = `${article?.title ?? ""} ${article?.summary ?? ""}`.toLowerCase();
  return list.some((k) => hay.includes(k));
}

export function filterArticles(articles, { readIds, unreadOnly, sourceFilter, muteKeywords }) {
  return (articles ?? []).filter((a) => {
    if (matchesKeywords(a, muteKeywords)) return false;
    if (unreadOnly && readIds?.has(a.id)) return false;
    if (sourceFilter && String(a.source ?? "").toLowerCase() !== sourceFilter.toLowerCase()) {
      return false;
    }
    return true;
  });
}
