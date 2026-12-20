// Clean readable article paragraph extractor for Herdr App Mod Reader View.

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

const BOILERPLATE = [
  "cookie",
  "privacy policy",
  "subscribe now",
  "sign up for",
  "all rights reserved",
  "javascript is required",
];

function decodeText(raw) {
  return String(raw ?? "")
    .replace(/<[^>]+>/g, " ")
    .replace(
      /&(?:amp|lt|gt|quot|#39|apos|nbsp|rsquo|lsquo|rdquo|ldquo|mdash|ndash|hellip);/g,
      (m) => ENTITIES[m] ?? m
    )
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)))
    .replace(/\s+/g, " ")
    .trim();
}

export function extractReadableParagraphs(html, maxParagraphs = 12) {
  const cleaned = String(html ?? "").replace(
    /<(script|style|nav|header|footer|aside|noscript)\b[^>]*>[\s\S]*?<\/\1>/gi,
    " "
  );
  const out = [];
  const re = /<p(?:\s[^>]*)?>([\s\S]*?)<\/p>/gi;
  let m;
  while ((m = re.exec(cleaned)) !== null) {
    const text = decodeText(m[1]);
    const lower = text.toLowerCase();
    if (text.length >= 40 && !BOILERPLATE.some((kw) => lower.includes(kw))) {
      out.push(text);
      if (out.length >= maxParagraphs) break;
    }
  }
  return out;
}

export async function fetchArticleExcerpt(url, fallbackSummary = "") {
  try {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const paragraphs = extractReadableParagraphs(await res.text(), 12);
    if (paragraphs.length > 0) return paragraphs;
  } catch {}
  return fallbackSummary.trim()
    ? [fallbackSummary.trim()]
    : ["Could not extract article text — click Open in Browser to read the full story."];
}
