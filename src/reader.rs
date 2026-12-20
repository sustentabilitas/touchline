use anyhow::{Context, Result};
use tap::Pipe;

/// Extracts clean readable paragraphs from an article's HTML body.
pub fn extract_readable_paragraphs(html: &str, max_paragraphs: usize) -> Vec<String> {
    let stripped = strip_ignored_blocks(html);
    let mut paragraphs = Vec::new();
    let lower = stripped.to_lowercase();
    let mut cursor = 0usize;

    while let Some(rel_start) = lower[cursor..].find("<p") {
        let tag_start = cursor + rel_start;
        let Some(rel_gt) = lower[tag_start..].find('>') else {
            break;
        };
        let content_start = tag_start + rel_gt + 1;
        let Some(rel_end) = lower[content_start..].find("</p>") else {
            break;
        };
        let content_end = content_start + rel_end;
        cursor = content_end + 4;

        let text = strip_tags_and_entities(&stripped[content_start..content_end]);
        if text.chars().count() >= 40 && !is_boilerplate(&text) {
            paragraphs.push(text);
            if paragraphs.len() >= max_paragraphs {
                break;
            }
        }
    }

    paragraphs
}

fn strip_ignored_blocks(html: &str) -> String {
    let mut out = html.to_string();
    for tag in ["script", "style", "nav", "header", "footer", "aside", "noscript"] {
        let open_pat = format!("<{tag}");
        let close_pat = format!("</{tag}>");
        loop {
            let lower = out.to_lowercase();
            let Some(start) = lower.find(&open_pat) else {
                break;
            };
            let end = lower[start..]
                .find(&close_pat)
                .map(|rel| start + rel + close_pat.len())
                .unwrap_or(out.len());
            out.replace_range(start..end, " ");
        }
    }
    out
}

fn strip_tags_and_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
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
        .replace("&hellip;", "…")
        .pipe(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn is_boilerplate(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "cookie",
        "privacy policy",
        "subscribe now",
        "sign up for",
        "all rights reserved",
        "javascript is required",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub async fn fetch_article_excerpt(
    client: &reqwest::Client,
    url: &str,
    fallback_summary: &str,
) -> Result<Vec<String>> {
    let html = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("failed fetching article at {url}"))?
        .error_for_status()
        .with_context(|| format!("HTTP error fetching article at {url}"))?
        .text()
        .await
        .context("failed reading article HTML")?;

    let paragraphs = extract_readable_paragraphs(&html, 12);
    if !paragraphs.is_empty() {
        Ok(paragraphs)
    } else if !fallback_summary.trim().is_empty() {
        Ok(vec![fallback_summary.trim().to_string()])
    } else {
        Ok(vec![
            "Could not extract article text — press [o] to read in your browser.".to_string(),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_clean_paragraphs_and_skips_nav_and_cookies() {
        let html = r#"
          <html><body>
            <nav><p>Home Football Premier League Scores Tables</p></nav>
            <script>var x = "<p>ignored script paragraph that is long enough</p>";</script>
            <article>
              <p>We use cookies and your privacy policy choices matter to us today.</p>
              <p>Arsenal &amp; Bukayo Saka controlled the tempo from the opening whistle in North London.</p>
              <p>Mikel Arteta praised the squad&rsquo;s defensive discipline after securing all three points.</p>
              <p>Short.</p>
            </article>
          </body></html>
        "#;
        let paras = extract_readable_paragraphs(html, 10);
        assert_eq!(paras.len(), 2);
        assert_eq!(
            paras[0],
            "Arsenal & Bukayo Saka controlled the tempo from the opening whistle in North London."
        );
        assert!(paras[1].contains("squad's defensive discipline"));
    }
}
