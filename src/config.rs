use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tap::Pipe;

fn default_team() -> String {
    "Arsenal".to_string()
}

fn default_refresh_interval_secs() -> u64 {
    300
}

fn default_use_default_feeds() -> bool {
    true
}

fn default_competitions() -> Vec<String> {
    vec!["eng.1".to_string(), "uefa.champions".to_string()]
}

fn default_highlight_keywords() -> Vec<String> {
    vec![
        "injury".to_string(),
        "lineup".to_string(),
        "transfer".to_string(),
        "confirmed".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FeedConfig {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub filter_by_team: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    #[serde(default = "default_team")]
    pub team: String,
    #[serde(default = "default_refresh_interval_secs")]
    pub refresh_interval_secs: u64,
    #[serde(default = "default_use_default_feeds")]
    pub use_default_feeds: bool,
    #[serde(default = "default_competitions")]
    pub competitions: Vec<String>,
    #[serde(default)]
    pub prompt_team_on_start: bool,
    #[serde(default)]
    pub rivals: Vec<String>,
    #[serde(default = "default_highlight_keywords")]
    pub highlight_keywords: Vec<String>,
    #[serde(default)]
    pub mute_keywords: Vec<String>,
    #[serde(default)]
    pub feeds: Vec<FeedConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            team: default_team(),
            refresh_interval_secs: default_refresh_interval_secs(),
            use_default_feeds: default_use_default_feeds(),
            competitions: default_competitions(),
            prompt_team_on_start: false,
            rivals: Vec::new(),
            highlight_keywords: default_highlight_keywords(),
            mute_keywords: Vec::new(),
            feeds: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub state_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let config_dir = env::var_os("HERDR_PLUGIN_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::config_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("touchline")
            });

        let state_dir = env::var_os("HERDR_PLUGIN_STATE_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::cache_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("touchline")
            });

        Self {
            config_dir,
            state_dir,
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn state_file(&self) -> PathBuf {
        self.state_dir.join("state.json")
    }
}

pub fn load_config(path: &Path) -> Result<(Config, bool)> {
    if !path.exists() {
        return Ok((Config::default(), false));
    }

    fs::read_to_string(path)
        .with_context(|| format!("failed to read config file at {}", path.display()))?
        .pipe(|raw| toml::from_str::<Config>(&raw))
        .with_context(|| format!("failed to parse config TOML at {}", path.display()))
        .map(|config| (config, true))
}

pub fn save_config(path: &Path, config: &Config) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create config directory {}", parent.display()))?;
    }

    toml::to_string_pretty(config)
        .context("failed to serialize config to TOML")?
        .pipe(|serialized| fs::write(path, serialized))
        .with_context(|| format!("failed to write config file at {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_config_returns_default_and_false() {
        let dir = tempdir().expect("create tempdir");
        let path = dir.path().join("config.toml");

        let (cfg, existed) = load_config(&path).expect("load missing config");
        assert!(!existed);
        assert_eq!(cfg, Config::default());
        assert_eq!(cfg.team, "Arsenal");
        assert_eq!(cfg.refresh_interval_secs, 300);
        assert!(cfg.use_default_feeds);
        assert!(cfg.feeds.is_empty());
    }

    #[test]
    fn round_trip_config_with_custom_feeds() {
        let dir = tempdir().expect("create tempdir");
        let path = dir.path().join("nested").join("config.toml");

        let original = Config {
            team: "Liverpool".to_string(),
            refresh_interval_secs: 120,
            use_default_feeds: false,
            competitions: vec![
                "eng.1".to_string(),
                "uefa.champions".to_string(),
                "eng.fa".to_string(),
            ],
            prompt_team_on_start: false,
            rivals: vec!["Arsenal".to_string(), "Manchester City".to_string()],
            highlight_keywords: vec!["injury".to_string(), "transfer".to_string()],
            mute_keywords: vec!["rumour".to_string()],
            feeds: vec![
                FeedConfig {
                    name: "BBC Sport".to_string(),
                    url: "https://feeds.bbci.co.uk/sport/football/rss.xml".to_string(),
                    filter_by_team: true,
                },
                FeedConfig {
                    name: "Club Blog".to_string(),
                    url: "https://example.com/feed.xml".to_string(),
                    filter_by_team: false,
                },
            ],
        };

        save_config(&path, &original).expect("save config");
        let (loaded, existed) = load_config(&path).expect("load saved config");

        assert!(existed);
        assert_eq!(loaded, original);
    }
}
