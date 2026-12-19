use std::collections::HashSet;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::{Config, FeedConfig};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewsArticle {
    pub id: String,
    pub title: String,
    pub url: String,
    pub source: String,
    pub summary: String,
    pub published_unix: Option<i64>,
}

fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.trim().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push_str(&format!("%{other:02X}"));
            }
        }
    }
    out
}

pub fn default_feeds_for_team(team: &str) -> Vec<FeedConfig> {
    let encoded_team = encode_query_component(team);
    let google_news_url = format!(
        "https://news.google.com/rss/search?q={encoded_team}+football+OR+%22premier+league%22+OR+%22champions+league%22&hl=en-GB&gl=GB&ceid=GB:en"
    );

    vec![
        FeedConfig {
            name: "BBC Sport".to_string(),
            url: "https://feeds.bbci.co.uk/sport/football/rss.xml".to_string(),
            filter_by_team: true,
        },
        FeedConfig {
            name: "Guardian".to_string(),
            url: "https://www.theguardian.com/football/rss".to_string(),
            filter_by_team: true,
        },
        FeedConfig {
            name: "Sky Sports".to_string(),
            url: "https://www.skysports.com/rss/12040".to_string(),
            filter_by_team: true,
        },
        FeedConfig {
            name: "Google News".to_string(),
            url: google_news_url,
            filter_by_team: false,
        },
    ]
}

pub fn effective_feeds(config: &Config) -> Vec<FeedConfig> {
    let mut feeds = if config.use_default_feeds {
        default_feeds_for_team(&config.team)
    } else {
        Vec::new()
    };
    feeds.extend(config.feeds.iter().cloned());
    feeds
}

pub fn matches_team_terms(title: &str, summary: &str, terms: &[String]) -> bool {
    let active_terms: Vec<String> = terms
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    if active_terms.is_empty() {
        return true;
    }

    let title_lower = title.to_lowercase();
    let summary_lower = summary.to_lowercase();

    active_terms
        .iter()
        .any(|term| title_lower.contains(term) || summary_lower.contains(term))
}

fn strip_html(input: &str) -> String {
    let mut without_tags = String::with_capacity(input.len());
    let mut in_tag = false;

    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                without_tags.push(' ');
            }
            '>' => {
                in_tag = false;
            }
            _ if !in_tag => without_tags.push(ch),
            _ => {}
        }
    }

    let decoded = without_tags
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&rsquo;", "'")
        .replace("&lsquo;", "'")
        .replace("&rdquo;", "\"")
        .replace("&ldquo;", "\"")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…");

    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn excerpt(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let slice: String = trimmed.chars().take(max_chars).collect();
    if let Some(pos) = slice.rfind(['.', '!', '?']) {
        if pos > max_chars / 2 {
            return slice[..=pos].trim().to_string();
        }
    }
    if let Some(pos) = slice.rfind(' ') {
        if pos > max_chars / 2 {
            return format!("{}…", slice[..pos].trim_end_matches([',', ';', ':', '-', ' ']));
        }
    }
    format!("{}…", slice.trim_end())
}

fn split_google_news_source(source_name: &str, title: &str) -> (String, String) {
    if source_name == "Google News" {
        if let Some((headline, publisher)) = title.rsplit_once(" - ") {
            let h = headline.trim();
            let p = publisher.trim();
            if !h.is_empty() && !p.is_empty() && p.len() <= 40 {
                return (p.to_string(), h.to_string());
            }
        }
    }
    (source_name.to_string(), title.to_string())
}

fn build_summary(title: &str, summary_raw: Option<&str>, content_raw: Option<&str>) -> String {
    let norm_title = normalize_title(title);
    for candidate in [summary_raw, content_raw].into_iter().flatten() {
        let cleaned = strip_html(candidate);
        if cleaned.is_empty() {
            continue;
        }
        let norm_clean = normalize_title(&cleaned);
        // Skip summaries that only repeat the headline (common in Google News RSS)
        if norm_clean == norm_title
            || (norm_clean.starts_with(&norm_title)
                && norm_clean.len() <= norm_title.len() + 45)
        {
            continue;
        }
        // Strip leading headline repetition if followed by real body text
        let body = if cleaned
            .to_lowercase()
            .starts_with(&title.to_lowercase())
        {
            cleaned[title.len()..].trim_start_matches([' ', '-', ':', '—', '–', '.'])
        } else {
            cleaned.as_str()
        };
        if !body.is_empty() {
            return excerpt(body, 280);
        }
    }
    String::new()
}

fn normalize_url(url: &str) -> String {
    let trimmed = url.trim();
    let without_fragment = trimmed.split('#').next().unwrap_or(trimmed);
    without_fragment.trim_end_matches('/').to_lowercase()
}

fn normalize_title(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn stable_hex_id(seed: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn parse_feed_bytes(
    source_name: &str,
    bytes: &[u8],
    filter_by_team: bool,
    team_terms: &[String],
) -> Result<Vec<NewsArticle>> {
    let feed = feed_rs::parser::parse(bytes)
        .with_context(|| format!("failed to parse RSS/Atom feed from {source_name}"))?;

    let mut articles = Vec::new();

    for entry in feed.entries {
        let raw_title = entry
            .title
            .as_ref()
            .map(|t| t.content.as_str())
            .unwrap_or_default();
        let cleaned_title = strip_html(raw_title);
        if cleaned_title.is_empty() {
            continue;
        }
        let (resolved_source, title) = split_google_news_source(source_name, &cleaned_title);

        let summary_raw = entry.summary.as_ref().map(|s| s.content.as_str());
        let content_raw = entry.content.as_ref().and_then(|c| c.body.as_deref());
        let summary = build_summary(&title, summary_raw, content_raw);

        if filter_by_team && !matches_team_terms(&title, &summary, team_terms) {
            continue;
        }

        let url = entry
            .links
            .iter()
            .find(|l| l.rel.as_deref() == Some("alternate") && !l.href.trim().is_empty())
            .or_else(|| entry.links.iter().find(|l| !l.href.trim().is_empty()))
            .map(|l| l.href.trim().to_string())
            .or_else(|| {
                let id = entry.id.trim();
                if id.starts_with("http://") || id.starts_with("https://") {
                    Some(id.to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        let id_seed = if !url.is_empty() {
            normalize_url(&url)
        } else {
            normalize_title(&title)
        };
        let id = stable_hex_id(&id_seed);

        let published_unix = entry.published.or(entry.updated).map(|dt| dt.timestamp());

        articles.push(NewsArticle {
            id,
            title,
            url,
            source: resolved_source,
            summary,
            published_unix,
        });
    }

    Ok(articles)
}

pub fn merge_and_sort_articles(batches: Vec<Vec<NewsArticle>>) -> Vec<NewsArticle> {
    let mut combined: Vec<NewsArticle> = batches.into_iter().flatten().collect();

    combined.sort_by(|a, b| {
        b.published_unix
            .cmp(&a.published_unix)
            .then_with(|| a.title.cmp(&b.title))
    });

    let mut seen_ids = HashSet::new();
    let mut seen_titles = HashSet::new();
    let mut deduped = Vec::with_capacity(combined.len());

    for article in combined {
        let norm_title = normalize_title(&article.title);
        if seen_ids.contains(&article.id) || seen_titles.contains(&norm_title) {
            continue;
        }
        seen_ids.insert(article.id.clone());
        seen_titles.insert(norm_title);
        deduped.push(article);
    }

    deduped
}

pub async fn fetch_feed(
    client: &reqwest::Client,
    feed: &FeedConfig,
    team_terms: &[String],
) -> Result<Vec<NewsArticle>> {
    let response = client
        .get(&feed.url)
        .send()
        .await
        .with_context(|| format!("failed to fetch feed {} from {}", feed.name, feed.url))?
        .error_for_status()
        .with_context(|| format!("HTTP error fetching feed {} from {}", feed.name, feed.url))?;

    let bytes = response
        .bytes()
        .await
        .with_context(|| format!("failed to read response body for feed {}", feed.name))?;

    parse_feed_bytes(&feed.name, &bytes, feed.filter_by_team, team_terms)
}

pub fn relative_age(published_unix: Option<i64>, now_unix: i64) -> String {
    let Some(published) = published_unix else {
        return String::new();
    };

    let diff = (now_unix - published).max(0);
    if diff < 60 {
        format!("{diff}s ago")
    } else if diff < 3_600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3_600)
    } else {
        format!("{}d ago", diff / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0">
  <channel>
    <title>BBC Sport - Football</title>
    <item>
      <title><![CDATA[<b>Arsenal</b> seal dramatic late win]]></title>
      <link>https://www.bbc.co.uk/sport/football/arsenal-win</link>
      <description><![CDATA[<p>Saka &amp; Odegaard shine in North London.</p>]]></description>
      <pubDate>Tue, 18 Feb 2025 20:00:00 GMT</pubDate>
    </item>
    <item>
      <title>Chelsea draw in Merseyside clash</title>
      <link>https://www.bbc.co.uk/sport/football/chelsea-draw</link>
      <description>A tight contest ends level.</description>
      <pubDate>Tue, 18 Feb 2025 19:00:00 GMT</pubDate>
    </item>
  </channel>
</rss>"#;

    const SAMPLE_ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Guardian Football</title>
  <entry>
    <title>Arsenal seal dramatic late win</title>
    <link href="https://www.theguardian.com/football/arsenal-win-dup" />
    <id>tag:guardian,2025:1</id>
    <updated>2025-02-18T20:00:00Z</updated>
    <summary>Duplicate title from another outlet.</summary>
  </entry>
  <entry>
    <title>Arsenal prepare for Champions League knockout tie</title>
    <link href="https://www.theguardian.com/football/arsenal-ucl" />
    <id>tag:guardian,2025:2</id>
    <updated>2025-02-18T22:30:00Z</updated>
    <summary>Arteta expects a stern European test.</summary>
  </entry>
</feed>"#;

    #[test]
    fn parses_rss_and_filters_by_team() {
        let terms = vec!["Arsenal".to_string(), "Gunners".to_string()];
        let filtered =
            parse_feed_bytes("BBC Sport", SAMPLE_RSS.as_bytes(), true, &terms).expect("parse RSS");

        assert_eq!(filtered.len(), 1);
        let article = &filtered[0];
        assert_eq!(article.title, "Arsenal seal dramatic late win");
        assert_eq!(article.summary, "Saka & Odegaard shine in North London.");
        assert_eq!(article.source, "BBC Sport");
        assert_eq!(article.url, "https://www.bbc.co.uk/sport/football/arsenal-win");
        assert_eq!(article.id.len(), 16);
        assert!(article.published_unix.is_some());

        let unfiltered = parse_feed_bytes("BBC Sport", SAMPLE_RSS.as_bytes(), false, &terms)
            .expect("parse unfiltered RSS");
        assert_eq!(unfiltered.len(), 2);

        let feeds = default_feeds_for_team("Manchester City");
        assert_eq!(feeds.len(), 4);
        assert!(feeds[3].url.contains("q=Manchester+City+football"));
        assert!(!feeds[3].filter_by_team);

        let now = 1_740_000_000;
        assert_eq!(relative_age(None, now), "");
        assert_eq!(relative_age(Some(now - 12), now), "12s ago");
        assert_eq!(relative_age(Some(now - 300), now), "5m ago");
        assert_eq!(relative_age(Some(now - 7_200), now), "2h ago");
        assert_eq!(relative_age(Some(now - 259_200), now), "3d ago");
    }

    #[test]
    fn merges_rss_and_atom_deduplicates_and_sorts_newest_first() {
        let terms = vec!["Arsenal".to_string()];
        let rss_batch =
            parse_feed_bytes("BBC Sport", SAMPLE_RSS.as_bytes(), true, &terms).expect("parse RSS");
        let atom_batch = parse_feed_bytes("Guardian", SAMPLE_ATOM.as_bytes(), true, &terms)
            .expect("parse Atom");

        let merged = merge_and_sort_articles(vec![rss_batch, atom_batch]);

        // Duplicate title across RSS and Atom is deduplicated -> 2 unique articles remain.
        assert_eq!(merged.len(), 2);
        assert_eq!(
            merged[0].title,
            "Arsenal prepare for Champions League knockout tie"
        );
        assert_eq!(merged[1].title, "Arsenal seal dramatic late win");
        assert!(merged[0].published_unix > merged[1].published_unix);
    }

    #[test]
    fn extracts_clean_summaries_and_google_news_publisher() {
        let gnews = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>Google News</title>
  <item>
    <title>Arsenal eye winter midfielder signing - The Athletic</title>
    <link>https://news.google.com/articles/1</link>
    <description>&lt;a href="https://news.google.com/articles/1"&gt;Arsenal eye winter midfielder signing - The Athletic&lt;/a&gt;&amp;nbsp;&amp;nbsp;&lt;font&gt;The Athletic&lt;/font&gt;</description>
  </item>
</channel></rss>"#;
        let items = parse_feed_bytes("Google News", gnews.as_bytes(), false, &[]).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].source, "The Athletic");
        assert_eq!(items[0].title, "Arsenal eye winter midfielder signing");
        assert_eq!(items[0].summary, "");

        let long = "Arsenal dominated possession from the opening whistle. ".repeat(10);
        let ex = excerpt(&long, 120);
        assert!(ex.len() <= 124);
        assert!(ex.ends_with('.') || ex.ends_with('…'));
    }
}
