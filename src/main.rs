use std::env;
use std::io;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use chrono::Utc;
use clap::{Parser, Subcommand};
use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use futures::future::join_all;
use futures::StreamExt;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;
use tokio::time::{interval_at, Instant, MissedTickBehavior};

use touchline::app::{App, AppAction, ViewMode};
use touchline::config::{load_config, save_config, AppPaths, Config};
use touchline::logo::{fetch_or_load_logo, LogoCells};
use touchline::matchday::{fetch_matchday, format_countdown, MatchdayInfo};
use touchline::news::{effective_feeds, fetch_feed, merge_and_sort_articles, NewsArticle};
use touchline::reader::fetch_article_excerpt;
use touchline::standings::{fetch_standings, Competition, CompetitionTable};
use touchline::state::{load_state, save_state};
use touchline::stats::{fetch_club_stats, ClubStats};
use touchline::{ui, PLUGIN_ID};

#[derive(Debug, Parser)]
#[command(name = "touchline", version, about = "Herdr TUI football tracker")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Launch the interactive Touchline TUI
    Tui {
        /// Open the Choose Club picker immediately on launch
        #[arg(long)]
        pick_team: bool,
    },
    /// Open the Touchline dashboard pane inside Herdr
    Open,
    /// Open the quick-glance Touchline popup inside Herdr
    Quick,
    /// Open Touchline directly on the Choose Club picker inside Herdr
    ChooseTeam,
    /// Print club standings, live score/next fixture & unread news count
    Status {
        /// Compact one-liner for status bars and workspace chrome
        #[arg(short, long)]
        compact: bool,
        /// Focus output on live match status (shows live score or next kickoff)
        #[arg(short, long)]
        live: bool,
    },
}

enum BgEvent {
    Standings(Competition, std::result::Result<CompetitionTable, String>),
    News(Vec<NewsArticle>, Vec<String>),
    Matchday(Box<MatchdayInfo>),
    Stats(Box<ClubStats>),
    Logo(Option<LogoCells>),
    Reader {
        article_id: String,
        paragraphs: Vec<String>,
    },
}

struct BgMessage {
    generation: u64,
    event: BgEvent,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command.unwrap_or(Commands::Tui { pick_team: false }) {
        Commands::Tui { pick_team } => run_tui(pick_team).await,
        Commands::Open => open_herdr_pane("dashboard"),
        Commands::Quick => open_herdr_pane("quick"),
        Commands::ChooseTeam => open_herdr_pane("choose-team"),
        Commands::Status { compact, live } => run_status(compact, live).await,
    }
}

fn build_http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("touchline/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .context("failed to build HTTP client")
}

fn open_herdr_pane(entrypoint: &str) -> Result<()> {
    let herdr_bin = env::var("HERDR_BIN_PATH")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "herdr".to_string());

    let status = Command::new(&herdr_bin)
        .args([
            "plugin",
            "pane",
            "open",
            "--plugin",
            PLUGIN_ID,
            "--entrypoint",
            entrypoint,
        ])
        .status()
        .with_context(|| format!("failed to launch '{herdr_bin}'"))?;

    if !status.success() {
        bail!("'{herdr_bin} plugin pane open' exited with status {status}");
    }

    Ok(())
}

fn format_comp_status(label: &str, table: Option<&CompetitionTable>, team: &str) -> String {
    match table.and_then(|t| t.find_team(team)) {
        Some(row) => format!("{label} #{} ({} pts)", row.rank, row.points),
        None => format!("{label} N/A"),
    }
}

#[derive(Clone, Copy)]
struct StatusFormat {
    compact: bool,
    live_only: bool,
}

fn configured_competitions(config: &Config) -> Vec<Competition> {
    let comps: Vec<Competition> = config
        .competitions
        .iter()
        .map(Competition::new)
        .filter(|c| !c.slug().is_empty())
        .collect();
    if comps.is_empty() {
        vec![
            Competition::premier_league(),
            Competition::champions_league(),
        ]
    } else {
        comps
    }
}

fn format_status_line(
    team: &str,
    comps: &[Competition],
    tables: &std::collections::BTreeMap<String, CompetitionTable>,
    matchday: &MatchdayInfo,
    unread: usize,
    now_unix: i64,
    fmt: StatusFormat,
) -> String {
    let (compact, live_only) = (fmt.compact, fmt.live_only);
    let abbr = comps
        .iter()
        .filter_map(|c| tables.get(c.slug()))
        .find_map(|t| {
            t.find_team(team)
                .map(|r| r.abbreviation.clone())
                .filter(|a| !a.is_empty())
        })
        .unwrap_or_else(|| team.chars().take(3).collect::<String>().to_uppercase());

    if live_only {
        if let Some(ref live) = matchday.live {
            let scorer = live
                .events
                .iter()
                .rev()
                .find(|e| !e.is_red_card)
                .map(|e| format!(" · ⚽ {} {}", e.player, e.minute))
                .unwrap_or_default();
            return if compact {
                format!(
                    "● LIVE {} {}-{} ({})",
                    abbr, live.home_score, live.away_score, live.clock
                )
            } else {
                format!(
                    "● LIVE {} · {} {}–{} {}{}",
                    live.clock, live.home_team, live.home_score, live.away_score, live.away_team, scorer
                )
            };
        }
        return if let Some(ref next) = matchday.next_fixture {
            let cd = format_countdown(next.kickoff_unix, now_unix);
            if compact {
                format!("{abbr} Next: {} ({cd})", next.away_team)
            } else {
                format!("No live match · Next: {} vs {} ({cd})", next.home_team, next.away_team)
            }
        } else if compact {
            format!("{abbr} Idle")
        } else {
            format!("{team}: No live or upcoming match")
        };
    }

    if compact {
        let rank_tag = comps
            .iter()
            .filter(|c| c.has_standings())
            .find_map(|c| {
                tables
                    .get(c.slug())
                    .and_then(|t| t.find_team(team))
                    .map(|r| format!("#{} {}", r.rank, c.short_tag()))
            })
            .unwrap_or_else(|| "—".to_string());
        let match_part = if let Some(ref live) = matchday.live {
            format!(" · LIVE {}-{} ({})", live.home_score, live.away_score, live.clock)
        } else if let Some(ref next) = matchday.next_fixture {
            let cd = format_countdown(next.kickoff_unix, now_unix);
            format!(" · Next ({cd})")
        } else {
            String::new()
        };
        let unread_part = if unread > 0 {
            format!(" · ●{unread}")
        } else {
            String::new()
        };
        return format!("{abbr} {rank_tag}{match_part}{unread_part}");
    }

    let comp_parts: Vec<String> = comps
        .iter()
        .filter(|c| c.has_standings())
        .map(|c| format_comp_status(&c.short_tag(), tables.get(c.slug()), team))
        .collect();
    let match_str = if let Some(ref live) = matchday.live {
        format!(
            " | LIVE {} {} {}-{} {}",
            live.clock, live.home_team, live.home_score, live.away_score, live.away_team
        )
    } else if let Some(ref next) = matchday.next_fixture {
        let cd = format_countdown(next.kickoff_unix, now_unix);
        format!(" | Next: {} vs {} ({cd})", next.home_team, next.away_team)
    } else {
        String::new()
    };
    let form_str = if matchday.recent_form.is_empty() {
        String::new()
    } else {
        let letters: String = matchday
            .recent_form
            .iter()
            .map(|m| m.result.letter())
            .collect::<Vec<_>>()
            .join("");
        format!(" | Form: {letters}")
    };

    format!(
        "{team} | {}{match_str}{form_str} | {unread} unread",
        comp_parts.join(" | ")
    )
}

async fn run_status(compact: bool, live_only: bool) -> Result<()> {
    let paths = AppPaths::resolve();
    let (config, _) = load_config(&paths.config_file())?;
    let mut cache = load_state(&paths.state_file());
    let client = build_http_client()?;
    let comps = configured_competitions(&config);

    let table_futs = comps
        .iter()
        .filter(|c| c.has_standings())
        .map(|comp| {
            let client = client.clone();
            let comp = comp.clone();
            async move { (comp.slug().to_string(), fetch_standings(&client, &comp).await) }
        });

    let mut updated = false;
    for (slug, res) in join_all(table_futs).await {
        if let Ok(table) = res {
            cache.tables.insert(slug, table);
            updated = true;
        }
    }

    let team_id = comps
        .iter()
        .filter_map(|c| cache.tables.get(c.slug()))
        .find_map(|t| {
            t.find_team(&config.team)
                .map(|r| r.team_id.clone())
                .filter(|id| !id.is_empty())
        })
        .unwrap_or_default();
    let matchday = fetch_matchday(&client, &comps, &team_id, &config.team, &config.rivals).await;
    cache.matchday = Some(matchday.clone());
    if updated || !team_id.is_empty() {
        cache.last_updated_unix = Some(Utc::now().timestamp());
        save_state(&paths.state_file(), &cache)?;
    }

    let unread = cache
        .articles
        .iter()
        .filter(|a| !cache.read_article_ids.contains(&a.id))
        .count();

    let line = format_status_line(
        &config.team,
        &comps,
        &cache.tables,
        &matchday,
        unread,
        Utc::now().timestamp(),
        StatusFormat {
            compact,
            live_only,
        },
    );
    println!("{line}");

    Ok(())
}

fn spawn_stats(
    client: reqwest::Client,
    primary_comp: Competition,
    team_id: String,
    next_event: Option<(Competition, String)>,
    tx: mpsc::UnboundedSender<BgMessage>,
    generation: u64,
) {
    tokio::spawn(async move {
        let next_ref = next_event.as_ref().map(|(c, id)| (c, id.as_str()));
        let stats = fetch_club_stats(&client, &primary_comp, &team_id, next_ref).await;
        let _ = tx.send(BgMessage {
            generation,
            event: BgEvent::Stats(Box::new(stats)),
        });
    });
}

fn spawn_logo(
    client: reqwest::Client,
    state_dir: std::path::PathBuf,
    team_id: String,
    logo_url: String,
    tx: mpsc::UnboundedSender<BgMessage>,
    generation: u64,
) {
    tokio::spawn(async move {
        let logo = fetch_or_load_logo(&client, &state_dir, &team_id, &logo_url).await;
        let _ = tx.send(BgMessage {
            generation,
            event: BgEvent::Logo(logo),
        });
    });
}

fn spawn_matchday(
    client: reqwest::Client,
    competitions: Vec<Competition>,
    team_id: String,
    team_name: String,
    rivals: Vec<String>,
    tx: mpsc::UnboundedSender<BgMessage>,
    generation: u64,
) {
    tokio::spawn(async move {
        let info = fetch_matchday(&client, &competitions, &team_id, &team_name, &rivals).await;
        let _ = tx.send(BgMessage {
            generation,
            event: BgEvent::Matchday(Box::new(info)),
        });
    });
}

fn spawn_refresh(
    client: reqwest::Client,
    config: Config,
    team_id: String,
    team_terms: Vec<String>,
    tx: mpsc::UnboundedSender<BgMessage>,
    generation: u64,
) -> usize {
    let comps = configured_competitions(&config);
    let table_comps: Vec<Competition> = comps
        .iter()
        .filter(|c| c.has_standings())
        .cloned()
        .collect();
    let mut spawned = 0usize;

    // 1. League standings for each configured table competition
    for comp in table_comps {
        let client = client.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            let res = fetch_standings(&client, &comp)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(BgMessage {
                generation,
                event: BgEvent::Standings(comp, res),
            });
        });
        spawned += 1;
    }

    // 2. All configured RSS/Atom news feeds concurrently
    {
        let client = client.clone();
        let tx = tx.clone();
        let feeds = effective_feeds(&config);
        tokio::spawn(async move {
            let futs = feeds.iter().map(|feed| {
                let client = client.clone();
                let feed = feed.clone();
                let terms = team_terms.clone();
                async move {
                    let name = feed.name.clone();
                    let res = fetch_feed(&client, &feed, &terms).await;
                    (name, res)
                }
            });

            let results = join_all(futs).await;
            let mut batches = Vec::new();
            let mut warnings = Vec::new();

            for (name, res) in results {
                match res {
                    Ok(articles) => batches.push(articles),
                    Err(err) => warnings.push(format!("{name}: {err}")),
                }
            }

            let merged = merge_and_sort_articles(batches);
            let _ = tx.send(BgMessage {
                generation,
                event: BgEvent::News(merged, warnings),
            });
        });
        spawned += 1;
    }

    // 3. Matchday (live score, next fixture, recent form, line-ups across all configured competitions)
    spawn_matchday(client, comps, team_id, config.team, config.rivals, tx, generation);
    spawned += 1;

    spawned
}

fn open_url(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("failed to open URL in browser: {url}"))?;

    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) -> Vec<AppAction> {
    if key.kind != KeyEventKind::Press {
        return Vec::new();
    }

    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return vec![AppAction::Quit];
    }

    if app.team_picker_open {
        return match key.code {
            KeyCode::Esc => app.cancel_team_picker(),
            KeyCode::Tab => {
                app.toggle_dont_show_picker_again();
                Vec::new()
            }
            KeyCode::Enter => app.confirm_team_picker(),
            KeyCode::Up => {
                app.move_up();
                Vec::new()
            }
            KeyCode::Down => {
                app.move_down();
                Vec::new()
            }
            KeyCode::Backspace => {
                app.team_query.pop();
                app.team_picker_selected = 0;
                Vec::new()
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                app.team_query.push(c);
                app.team_picker_selected = 0;
                Vec::new()
            }
            _ => Vec::new(),
        };
    }

    match key.code {
        KeyCode::Char('q') => vec![AppAction::Quit],
        KeyCode::Esc | KeyCode::Char('0') => {
            app.view = ViewMode::Dashboard;
            Vec::new()
        }
        KeyCode::Char('l') => {
            app.view = ViewMode::Lineups;
            Vec::new()
        }
        KeyCode::Char('x') => {
            app.view = ViewMode::Stats;
            Vec::new()
        }
        KeyCode::Char('v') => {
            app.open_fixtures();
            Vec::new()
        }
        KeyCode::Char(c @ '1'..='9') => {
            let idx = (c as usize) - ('1' as usize);
            let table_comps = app.table_competitions();
            if let Some(comp) = table_comps.get(idx) {
                app.open_full_table(comp.clone());
            } else if c == '3' {
                app.view = ViewMode::Stats;
            }
            Vec::new()
        }
        KeyCode::Char('j') | KeyCode::Down => {
            app.move_down();
            Vec::new()
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.move_up();
            Vec::new()
        }
        KeyCode::Char('u') => {
            if app.view == ViewMode::Dashboard {
                app.toggle_unread_only();
            }
            Vec::new()
        }
        KeyCode::Char('s') => {
            if app.view == ViewMode::Dashboard {
                app.cycle_source_filter();
            }
            Vec::new()
        }
        KeyCode::Char('f') => {
            app.view = ViewMode::FeedManager;
            app.feed_selected = 0;
            Vec::new()
        }
        KeyCode::Char(' ') => match app.view {
            ViewMode::Dashboard => app.open_reader_for_selected(),
            ViewMode::FeedManager if app.feed_selected == 0 => app.toggle_default_feeds(),
            _ => Vec::new(),
        },
        KeyCode::Char('d') | KeyCode::Backspace => {
            if app.view == ViewMode::FeedManager {
                app.remove_selected_custom_feed()
            } else {
                Vec::new()
            }
        }
        KeyCode::Enter => match app.view {
            ViewMode::Dashboard => vec![app.open_selected_article()],
            ViewMode::FeedManager if app.feed_selected == 0 => app.toggle_default_feeds(),
            _ => Vec::new(),
        },
        KeyCode::Char('o') => match app.view {
            ViewMode::Dashboard => vec![app.open_selected_article()],
            ViewMode::Reader => app
                .reader_article
                .as_ref()
                .map(|a| a.url.clone())
                .filter(|u| !u.is_empty())
                .map(|u| vec![AppAction::OpenUrl(u)])
                .unwrap_or_default(),
            _ => Vec::new(),
        },
        KeyCode::Char('m') => {
            if app.view == ViewMode::Dashboard {
                vec![app.toggle_selected_read()]
            } else {
                Vec::new()
            }
        }
        KeyCode::Char('M') => vec![app.mark_all_read()],
        KeyCode::Char('t') => {
            app.team_picker_open = true;
            app.team_query.clear();
            app.team_picker_selected = 0;
            Vec::new()
        }
        KeyCode::Char('r') => vec![AppAction::Refresh],
        _ => Vec::new(),
    }
}

async fn run_tui(pick_team: bool) -> Result<()> {
    let paths = AppPaths::resolve();
    let (config, config_existed) = load_config(&paths.config_file())?;
    let cache = load_state(&paths.state_file());
    let client = build_http_client()?;

    let open_picker = pick_team || !config_existed || config.prompt_team_on_start;
    let mut app = App::new(config, cache, open_picker);

    enable_raw_mode().context("failed to enable terminal raw mode")?;
    let mut stdout = io::stdout();
    if let Err(err) = execute!(stdout, EnterAlternateScreen) {
        let _ = disable_raw_mode();
        return Err(err).context("failed to enter alternate screen");
    }

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = match Terminal::new(backend) {
        Ok(t) => t,
        Err(err) => {
            let _ = disable_raw_mode();
            let _ = execute!(io::stdout(), LeaveAlternateScreen);
            return Err(err).context("failed to initialize Ratatui terminal");
        }
    };

    let run_result = run_event_loop(&mut terminal, &mut app, &paths, &client).await;

    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();

    run_result
}

async fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    paths: &AppPaths,
    client: &reqwest::Client,
) -> Result<()> {
    let (bg_tx, mut bg_rx) = mpsc::unbounded_channel::<BgMessage>();
    let mut events = EventStream::new();

    let mut generation: u64 = 1;
    let mut matchday_fetched_with_id = !app.resolved_team_id().is_empty();
    let mut logo_fetched_with_id = !app.resolved_team_id().is_empty();
    app.refreshing = true;
    app.warnings.clear();
    let mut pending_tasks = spawn_refresh(
        client.clone(),
        app.config.clone(),
        app.resolved_team_id(),
        app.team_terms(),
        bg_tx.clone(),
        generation,
    );
    if logo_fetched_with_id {
        spawn_logo(
            client.clone(),
            paths.state_dir.clone(),
            app.resolved_team_id(),
            app.resolved_logo_url(),
            bg_tx.clone(),
            generation,
        );
    }

    let refresh_period = Duration::from_secs(app.config.refresh_interval_secs.max(30));
    let mut refresh_timer = interval_at(Instant::now() + refresh_period, refresh_period);
    refresh_timer.set_missed_tick_behavior(MissedTickBehavior::Delay);

    let live_period = Duration::from_secs(45);
    let mut live_timer = interval_at(Instant::now() + live_period, live_period);
    live_timer.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;

        tokio::select! {
            maybe_event = events.next() => {
                match maybe_event {
                    Some(Ok(Event::Key(key))) => {
                        let actions = handle_key(app, key);
                        let mut should_quit = false;
                        for action in actions {
                            match action {
                                AppAction::None => {}
                                AppAction::Quit => {
                                    should_quit = true;
                                }
                                AppAction::Refresh => {
                                    generation += 1;
                                    matchday_fetched_with_id = !app.resolved_team_id().is_empty();
                                    logo_fetched_with_id = !app.resolved_team_id().is_empty();
                                    app.logo = None;
                                    app.refreshing = true;
                                    app.warnings.clear();
                                    pending_tasks = spawn_refresh(
                                        client.clone(),
                                        app.config.clone(),
                                        app.resolved_team_id(),
                                        app.team_terms(),
                                        bg_tx.clone(),
                                        generation,
                                    );
                                    if logo_fetched_with_id {
                                        spawn_logo(
                                            client.clone(),
                                            paths.state_dir.clone(),
                                            app.resolved_team_id(),
                                            app.resolved_logo_url(),
                                            bg_tx.clone(),
                                            generation,
                                        );
                                    }
                                }
                                AppAction::OpenUrl(url) => {
                                    if let Err(err) = open_url(&url) {
                                        app.warnings.push(err.to_string());
                                    }
                                    if let Err(err) = save_state(&paths.state_file(), &app.to_state_cache()) {
                                        app.warnings.push(format!("state save failed: {err}"));
                                    }
                                }
                                AppAction::FetchReader {
                                    article_id,
                                    url,
                                    fallback_summary,
                                } => {
                                    let client = client.clone();
                                    let tx = bg_tx.clone();
                                    let gen = generation;
                                    tokio::spawn(async move {
                                        let paragraphs = fetch_article_excerpt(
                                            &client,
                                            &url,
                                            &fallback_summary,
                                        )
                                        .await
                                        .unwrap_or_else(|_| {
                                            if fallback_summary.trim().is_empty() {
                                                vec!["Could not load article — press [o] to open in browser.".to_string()]
                                            } else {
                                                vec![fallback_summary]
                                            }
                                        });
                                        let _ = tx.send(BgMessage {
                                            generation: gen,
                                            event: BgEvent::Reader {
                                                article_id,
                                                paragraphs,
                                            },
                                        });
                                    });
                                }
                                AppAction::SaveConfig => {
                                    if let Err(err) = save_config(&paths.config_file(), &app.config) {
                                        app.warnings.push(format!("config save failed: {err}"));
                                    }
                                }
                                AppAction::SaveState => {
                                    if let Err(err) = save_state(&paths.state_file(), &app.to_state_cache()) {
                                        app.warnings.push(format!("state save failed: {err}"));
                                    }
                                }
                            }
                        }
                        if should_quit {
                            break;
                        }
                    }
                    Some(Ok(Event::Resize(_, _))) => {}
                    Some(Ok(_)) => {}
                    Some(Err(err)) => {
                        app.warnings.push(format!("input error: {err}"));
                    }
                    None => break,
                }
            }
            Some(msg) = bg_rx.recv() => {
                if msg.generation != generation {
                    continue;
                }

                pending_tasks = pending_tasks.saturating_sub(1);
                if pending_tasks == 0 {
                    app.refreshing = false;
                }

                match msg.event {
                    BgEvent::Standings(comp, Ok(table)) => {
                        app.tables.insert(comp.slug().to_string(), table);
                        if !matchday_fetched_with_id {
                            let resolved_id = app.resolved_team_id();
                            if !resolved_id.is_empty() {
                                matchday_fetched_with_id = true;
                                pending_tasks += 1;
                                spawn_matchday(
                                    client.clone(),
                                    app.configured_competitions(),
                                    resolved_id,
                                    app.config.team.clone(),
                                    app.config.rivals.clone(),
                                    bg_tx.clone(),
                                    generation,
                                );
                            }
                        }
                        if !logo_fetched_with_id {
                            let resolved_id = app.resolved_team_id();
                            let resolved_url = app.resolved_logo_url();
                            if !resolved_id.is_empty() && !resolved_url.is_empty() {
                                logo_fetched_with_id = true;
                                spawn_logo(
                                    client.clone(),
                                    paths.state_dir.clone(),
                                    resolved_id,
                                    resolved_url,
                                    bg_tx.clone(),
                                    generation,
                                );
                            }
                        }
                        app.last_updated_unix = Some(Utc::now().timestamp());
                        if let Err(err) = save_state(&paths.state_file(), &app.to_state_cache()) {
                            app.warnings.push(format!("state save failed: {err}"));
                        }
                    }
                    BgEvent::Standings(comp, Err(err)) => {
                        app.warnings.push(format!("{}: {err}", comp.title()));
                    }
                    BgEvent::News(articles, warnings) => {
                        if !articles.is_empty() || warnings.is_empty() {
                            app.articles = articles;
                            if app.articles.is_empty() {
                                app.news_selected = 0;
                            } else {
                                app.news_selected = app.news_selected.min(app.articles.len() - 1);
                            }
                            app.last_updated_unix = Some(Utc::now().timestamp());
                            if let Err(err) = save_state(&paths.state_file(), &app.to_state_cache()) {
                                app.warnings.push(format!("state save failed: {err}"));
                            }
                        }
                        app.warnings.extend(warnings);
                    }
                    BgEvent::Matchday(info) => {
                        let next_ev = info
                            .next_fixture
                            .as_ref()
                            .map(|f| (f.competition.clone(), f.event_id.clone()));
                        app.matchday = Some(*info);
                        let resolved_id = app.resolved_team_id();
                        if !resolved_id.is_empty() {
                            let primary_comp = app
                                .table_competitions()
                                .into_iter()
                                .next()
                                .unwrap_or_else(Competition::premier_league);
                            spawn_stats(
                                client.clone(),
                                primary_comp,
                                resolved_id,
                                next_ev,
                                bg_tx.clone(),
                                generation,
                            );
                        }
                        app.last_updated_unix = Some(Utc::now().timestamp());
                        if let Err(err) = save_state(&paths.state_file(), &app.to_state_cache()) {
                            app.warnings.push(format!("state save failed: {err}"));
                        }
                    }
                    BgEvent::Stats(stats) => {
                        app.stats = Some(*stats);
                        if let Err(err) = save_state(&paths.state_file(), &app.to_state_cache()) {
                            app.warnings.push(format!("state save failed: {err}"));
                        }
                    }
                    BgEvent::Logo(logo) => {
                        app.logo = logo;
                    }
                    BgEvent::Reader {
                        article_id,
                        paragraphs,
                    } => {
                        if app
                            .reader_article
                            .as_ref()
                            .is_some_and(|a| a.id == article_id)
                        {
                            app.reader_paragraphs = paragraphs;
                            app.reader_loading = false;
                        }
                    }
                }
            }
            _ = live_timer.tick() => {
                if !app.refreshing && app.matchday.as_ref().is_some_and(|m| m.is_live()) {
                    let resolved_id = app.resolved_team_id();
                    spawn_matchday(
                        client.clone(),
                        app.configured_competitions(),
                        resolved_id,
                        app.config.team.clone(),
                        app.config.rivals.clone(),
                        bg_tx.clone(),
                        generation,
                    );
                }
            }
            _ = refresh_timer.tick() => {
                if !app.refreshing {
                    generation += 1;
                    matchday_fetched_with_id = !app.resolved_team_id().is_empty();
                    app.refreshing = true;
                    app.warnings.clear();
                    pending_tasks = spawn_refresh(
                        client.clone(),
                        app.config.clone(),
                        app.resolved_team_id(),
                        app.team_terms(),
                        bg_tx.clone(),
                        generation,
                    );
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use touchline::state::AppStateCache;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn handle_key_navigation_and_team_picker() {
        let mut app = App::new(Config::default(), AppStateCache::default(), false);

        assert_eq!(handle_key(&mut app, press(KeyCode::Char('1'))), Vec::new());
        assert_eq!(app.view, ViewMode::FullTable(Competition::premier_league()));

        assert_eq!(handle_key(&mut app, press(KeyCode::Char('2'))), Vec::new());
        assert_eq!(app.view, ViewMode::FullTable(Competition::champions_league()));

        assert_eq!(handle_key(&mut app, press(KeyCode::Esc)), Vec::new());
        assert_eq!(app.view, ViewMode::Dashboard);

        assert_eq!(handle_key(&mut app, press(KeyCode::Char('v'))), Vec::new());
        assert_eq!(app.view, ViewMode::Fixtures);

        assert_eq!(handle_key(&mut app, press(KeyCode::Esc)), Vec::new());
        assert_eq!(app.view, ViewMode::Dashboard);

        assert_eq!(
            handle_key(&mut app, press(KeyCode::Char('r'))),
            vec![AppAction::Refresh]
        );

        // Open team picker, type query, backspace, and cancel with Esc
        assert_eq!(handle_key(&mut app, press(KeyCode::Char('t'))), Vec::new());
        assert!(app.team_picker_open);

        handle_key(&mut app, press(KeyCode::Char('L')));
        handle_key(&mut app, press(KeyCode::Char('i')));
        assert_eq!(app.team_query, "Li");

        handle_key(&mut app, press(KeyCode::Backspace));
        assert_eq!(app.team_query, "L");

        handle_key(&mut app, press(KeyCode::Esc));
        assert!(!app.team_picker_open);
        assert!(app.team_query.is_empty());

        // Quit with q and Ctrl+C
        assert_eq!(
            handle_key(&mut app, press(KeyCode::Char('q'))),
            vec![AppAction::Quit]
        );
        assert_eq!(
            handle_key(
                &mut app,
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
            ),
            vec![AppAction::Quit]
        );

        // Release events are ignored
        let mut release = press(KeyCode::Char('q'));
        release.kind = KeyEventKind::Release;
        assert!(handle_key(&mut app, release).is_empty());
    }

    #[test]
    fn format_status_line_supports_compact_and_live_flags() {
        use touchline::matchday::{LiveMatch, MatchEventNote};
        use touchline::standings::TeamRow;

        let pl = CompetitionTable {
            competition: Competition::premier_league(),
            rows: vec![TeamRow {
                team_id: "359".into(),
                logo_url: String::new(),
                rank: 1,
                name: "Arsenal".into(),
                short_name: "Arsenal".into(),
                abbreviation: "ARS".into(),
                played: 15,
                won: 10,
                drawn: 4,
                lost: 1,
                gf: 25,
                ga: 12,
                gd: 13,
                points: 34,
            }],
        };
        let mut tables = std::collections::BTreeMap::new();
        tables.insert("eng.1".to_string(), pl);
        let comps = vec![Competition::premier_league()];
        let md = MatchdayInfo {
            live: Some(LiveMatch {
                event_id: "401".into(),
                competition: Competition::premier_league(),
                clock: "67'".into(),
                home_team: "Arsenal".into(),
                away_team: "Man Utd".into(),
                home_score: 2,
                away_score: 1,
                events: vec![MatchEventNote {
                    minute: "61'".into(),
                    player: "D. Rice".into(),
                    is_red_card: false,
                }],
            }),
            ..Default::default()
        };

        let compact = format_status_line(
            "Arsenal",
            &comps,
            &tables,
            &md,
            3,
            1_700_000_000,
            StatusFormat {
                compact: true,
                live_only: false,
            },
        );
        assert_eq!(compact, "ARS #1 PL · LIVE 2-1 (67') · ●3");

        let live_full = format_status_line(
            "Arsenal",
            &comps,
            &tables,
            &md,
            3,
            1_700_000_000,
            StatusFormat {
                compact: false,
                live_only: true,
            },
        );
        assert!(live_full.contains("● LIVE 67'"));
        assert!(live_full.contains("D. Rice 61'"));

        let live_compact = format_status_line(
            "Arsenal",
            &comps,
            &tables,
            &md,
            3,
            1_700_000_000,
            StatusFormat {
                compact: true,
                live_only: true,
            },
        );
        assert_eq!(live_compact, "● LIVE ARS 2-1 (67')");
    }
}
