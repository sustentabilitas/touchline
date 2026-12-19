use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tap::Pipe;

use crate::matchday::MatchdayInfo;
use crate::news::NewsArticle;
use crate::standings::CompetitionTable;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppStateCache {
    pub premier_league: Option<CompetitionTable>,
    pub champions_league: Option<CompetitionTable>,
    pub matchday: Option<MatchdayInfo>,
    pub articles: Vec<NewsArticle>,
    pub last_updated_unix: Option<i64>,
    pub read_article_ids: HashSet<String>,
}

pub fn load_state(path: &Path) -> AppStateCache {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_state(path: &Path, state: &AppStateCache) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create state directory {}", parent.display()))?;
    }

    serde_json::to_string_pretty(state)
        .context("failed to serialize state cache to JSON")?
        .pipe(|serialized| fs::write(path, serialized))
        .with_context(|| format!("failed to write state cache at {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_or_corrupt_state_returns_default() {
        let dir = tempdir().expect("create tempdir");
        let missing_path = dir.path().join("missing.json");

        let state = load_state(&missing_path);
        assert!(state.premier_league.is_none());
        assert!(state.champions_league.is_none());
        assert!(state.articles.is_empty());
        assert!(state.last_updated_unix.is_none());
        assert!(state.read_article_ids.is_empty());

        let corrupt_path = dir.path().join("corrupt.json");
        fs::write(&corrupt_path, "{ not valid json").expect("write corrupt state");

        let state = load_state(&corrupt_path);
        assert!(state.premier_league.is_none());
        assert!(state.champions_league.is_none());
        assert!(state.articles.is_empty());
        assert!(state.last_updated_unix.is_none());
        assert!(state.read_article_ids.is_empty());
    }

    #[test]
    fn round_trip_state_preserves_read_ids() {
        let dir = tempdir().expect("create tempdir");
        let path = dir.path().join("nested").join("state.json");

        let mut read_ids = HashSet::new();
        read_ids.insert("article-1".to_string());
        read_ids.insert("article-2".to_string());

        let original = AppStateCache {
            premier_league: None,
            champions_league: None,
            matchday: None,
            articles: Vec::new(),
            last_updated_unix: Some(1_735_000_000),
            read_article_ids: read_ids.clone(),
        };

        save_state(&path, &original).expect("save state");
        let loaded = load_state(&path);

        assert_eq!(loaded.last_updated_unix, Some(1_735_000_000));
        assert_eq!(loaded.read_article_ids, read_ids);
    }
}
