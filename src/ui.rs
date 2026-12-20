use chrono::Utc;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::Frame;

use crate::app::{App, ViewMode};
use crate::matchday::{
    fixture_opponent_venue, format_countdown, format_local_kickoff, FormResult, UpcomingFixture,
};
use crate::news::relative_age;
use crate::standings::{Competition, CompetitionTable};

pub fn truncate(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }

    let char_count = s.chars().count();
    if char_count <= max_chars {
        return s.to_string();
    }

    if max_chars == 1 {
        return "…".to_string();
    }

    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

pub fn draw(frame: &mut Frame, app: &App) {
    let now_unix = Utc::now().timestamp();
    let area = frame.area();

    let header_height = if app.logo.is_some() { 3 } else { 1 };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(header_height),
            Constraint::Min(10),
            Constraint::Length(1),
        ])
        .split(area);

    draw_header(frame, app, chunks[0], now_unix);

    match &app.view {
        ViewMode::Dashboard => draw_dashboard(frame, app, chunks[1], now_unix),
        ViewMode::FullTable(comp) => draw_full_table(frame, app, comp, chunks[1], now_unix),
        ViewMode::Lineups => draw_lineups(frame, app, chunks[1]),
        ViewMode::Stats => draw_stats(frame, app, chunks[1]),
        ViewMode::Fixtures => draw_fixtures(frame, app, chunks[1], now_unix),
        ViewMode::Reader => draw_reader(frame, app, chunks[1], now_unix),
        ViewMode::FeedManager => draw_feed_manager(frame, app, chunks[1]),
    }

    draw_footer(frame, app, chunks[2]);

    if app.team_picker_open {
        draw_team_picker(frame, app, area);
    }
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect, now_unix: i64) {
    let unread = app.unread_count();
    let unread_style = if unread > 0 {
        Style::default()
            .fg(Color::Green)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let status_text = if app.refreshing {
        "Refreshing...".to_string()
    } else if let Some(ts) = app.last_updated_unix {
        let age = relative_age(Some(ts), now_unix);
        format!("Updated {age}")
    } else {
        "Not synced yet".to_string()
    };

    let status_style = if app.refreshing {
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let header = Line::from(vec![
        Span::styled(
            " TOUCHLINE ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(
            &app.config.team,
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  ·  "),
        Span::styled(format!("● {unread} unread"), unread_style),
        Span::raw("  ·  "),
        Span::styled(status_text, status_style),
    ]);

    if let Some(ref logo) = app.logo {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(logo.width as u16 + 2), Constraint::Min(10)])
            .split(area);
        frame.render_widget(Paragraph::new(logo.to_lines()), cols[0]);
        let title_lines = vec![
            Line::from(""),
            header,
            Line::from(""),
        ];
        frame.render_widget(Paragraph::new(title_lines), cols[1]);
    } else {
        frame.render_widget(Paragraph::new(header), area);
    }
}

fn draw_dashboard(frame: &mut Frame, app: &App, area: Rect, now_unix: i64) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(11),
            Constraint::Min(8),
        ])
        .split(area);

    draw_matchday_banner(frame, app, rows[0], now_unix);

    let table_comps = app.table_competitions();
    let visible_count = table_comps.len().clamp(1, 3);
    let pct = (100 / visible_count) as u16;
    let constraints: Vec<Constraint> = (0..visible_count)
        .map(|_| Constraint::Percentage(pct))
        .collect();
    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(constraints)
        .split(rows[1]);

    for (idx, comp) in table_comps.iter().take(visible_count).enumerate() {
        let title = format!(" {} [{}] ", comp.title(), idx + 1);
        draw_standings_card(frame, &title, app, app.table_for(comp), cards[idx]);
    }

    draw_news_panel(frame, app, rows[2], now_unix);
}

fn draw_matchday_banner(frame: &mut Frame, app: &App, area: Rect, now_unix: i64) {
    let is_live = app.matchday.as_ref().is_some_and(|m| m.is_live());
    let block = Block::default()
        .title(if is_live {
            " ● MATCHDAY LIVE [3] Line-ups "
        } else {
            " Matchday & Form [3] Line-ups "
        })
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if is_live { Color::Red } else { Color::DarkGray }));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(md) = app.matchday.as_ref() else {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "Loading fixtures, live score & form...",
                Style::default().fg(Color::DarkGray),
            )),
            inner,
        );
        return;
    };

    let mut spans: Vec<Span<'static>> = Vec::new();
    if let Some(ref live) = md.live {
        let comp_tag = live.competition.short_tag();
        spans.push(Span::styled(
            format!("● LIVE {} ", live.clock),
            Style::default()
                .fg(Color::Red)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(
                "{} {} – {} {} [{}]",
                live.home_team, live.home_score, live.away_score, live.away_team, comp_tag
            ),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ));
        if !live.events.is_empty() {
            let notes: Vec<String> = live
                .events
                .iter()
                .take(4)
                .map(|e| {
                    let icon = if e.is_red_card { "🟥" } else { "⚽" };
                    format!("{icon} {} {}", e.player, e.minute)
                })
                .collect();
            spans.push(Span::raw("  |  "));
            spans.push(Span::styled(notes.join(", "), Style::default().fg(Color::White)));
        }
    } else if let Some(ref next) = md.next_fixture {
        let comp_tag = next.competition.short_tag();
        let when = format_local_kickoff(next.kickoff_unix);
        let countdown = format_countdown(next.kickoff_unix, now_unix);
        spans.push(Span::styled("Next: ", Style::default().fg(Color::Cyan)));
        spans.push(Span::styled(
            format!("{} vs {}", next.home_team, next.away_team),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" · {when} ({countdown}) [{comp_tag}]"),
            Style::default().fg(Color::Gray),
        ));
    } else {
        spans.push(Span::styled(
            "No upcoming PL/UCL fixture found",
            Style::default().fg(Color::DarkGray),
        ));
    }

    if !md.recent_form.is_empty() {
        spans.push(Span::raw("  |  Form: "));
        for m in &md.recent_form {
            let color = match m.result {
                FormResult::Win => Color::Green,
                FormResult::Draw => Color::Yellow,
                FormResult::Loss => Color::Red,
            };
            spans.push(Span::styled(
                format!("{} ", m.result.letter()),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ));
        }
    }

    if !md.rival_matches.is_empty() {
        spans.push(Span::raw(" | "));
        spans.push(Span::styled(
            "Rivals: ",
            Style::default()
                .fg(Color::Magenta)
                .add_modifier(Modifier::BOLD),
        ));
        for (i, rm) in md.rival_matches.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw(" · "));
            }
            let txt = format!(
                "{} {}-{} {} ({})",
                rm.home_team, rm.home_score, rm.away_score, rm.away_team, rm.status
            );
            spans.push(Span::styled(
                txt,
                Style::default().fg(if rm.is_live {
                    Color::Magenta
                } else {
                    Color::Gray
                }),
            ));
        }
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), inner);
}

fn draw_lineups(frame: &mut Frame, app: &App, area: Rect) {
    let Some(lineups) = app.matchday.as_ref().and_then(|m| m.lineups.as_ref()) else {
        let block = Block::default()
            .title(" Line-ups ([Esc] Back) ")
            .borders(Borders::ALL);
        frame.render_widget(
            Paragraph::new("No line-ups available yet. Check back ~60 minutes before kick-off.")
                .style(Style::default().fg(Color::DarkGray))
                .block(block),
            area,
        );
        return;
    };

    let outer = Block::default()
        .title(format!(
            " {} · {} ([Esc] Back) ",
            lineups.label,
            lineups.competition.title()
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner);

    let club_lower = app.config.team.to_lowercase();
    for (idx, team) in lineups.teams.iter().take(2).enumerate() {
        let is_club = team.team_name.to_lowercase().contains(&club_lower)
            || club_lower.contains(&team.team_name.to_lowercase());
        let title = if team.formation.is_empty() {
            format!(" {} ", team.team_name)
        } else {
            format!(" {} ({}) ", team.team_name, team.formation)
        };
        let card = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if is_club { Color::Yellow } else { Color::DarkGray }));
        let card_inner = card.inner(cols[idx]);
        frame.render_widget(card, cols[idx]);

        let mut lines: Vec<Line<'static>> = vec![Line::from(Span::styled(
            "Starting XI",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ))];
        for p in &team.starters {
            lines.push(Line::from(vec![
                Span::styled(format!("{:>2} ", p.jersey), Style::default().fg(Color::Yellow)),
                Span::styled(format!("{:<4} ", p.position), Style::default().fg(Color::DarkGray)),
                Span::raw(p.name.clone()),
            ]));
        }
        if !team.substitutes.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Substitutes",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )));
            let subs_text = team
                .substitutes
                .iter()
                .map(|s| format!("#{} {}", s.jersey, s.name))
                .collect::<Vec<_>>()
                .join(" · ");
            lines.push(Line::from(Span::styled(
                subs_text,
                Style::default().fg(Color::Gray),
            )));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), card_inner);
    }
}

fn draw_standings_card(
    frame: &mut Frame,
    title: &str,
    app: &App,
    table: Option<&CompetitionTable>,
    area: Rect,
) {
    let team = app.config.team.as_str();
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(table) = table else {
        let loading = Paragraph::new(Line::from(Span::styled(
            "Loading standings...",
            Style::default().fg(Color::DarkGray),
        )));
        frame.render_widget(loading, inner);
        return;
    };

    let mut lines: Vec<Line<'static>> = Vec::with_capacity(8);

    // Highlighted club summary line
    if let Some(club) = table.find_team(team) {
        let club_line = format!(
            "#{} {}  {} pts  ({} {} {} {}  {:+})",
            club.rank,
            truncate(&club.short_name, 14),
            club.points,
            club.played,
            club.won,
            club.drawn,
            club.lost,
            club.gd
        );
        lines.push(Line::from(Span::styled(
            truncate(&club_line, inner.width as usize),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )));
    } else {
        let absent = format!("{team} — Not in competition");
        lines.push(Line::from(Span::styled(
            truncate(&absent, inner.width as usize),
            Style::default().fg(Color::DarkGray),
        )));
    }

    // Blank separator line
    lines.push(Line::from(""));

    // Column widths: marker(2) + pos(3) + space(1) + team(flex) + space(1) + P(2) + space(1) + GD(4) + space(1) + Pts(3)
    let fixed_width: usize = 2 + 3 + 1 + 1 + 2 + 1 + 4 + 1 + 3;
    let team_width = (inner.width as usize).saturating_sub(fixed_width).max(6);

    let header_line = format!(
        "  {:>3} {:<team_width$} {:>2} {:>4} {:>3}",
        "Pos", "Team", "P", "GD", "Pts"
    );
    lines.push(Line::from(Span::styled(
        truncate(&header_line, inner.width as usize),
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )));

    // 5 context rows centered around the club
    for (row, is_club) in table.context_rows(team, 5) {
        let is_rival = !is_club && app.is_rival_team(row);
        let marker = if is_club {
            ">"
        } else if is_rival {
            "~"
        } else {
            " "
        };
        let short = truncate(&row.short_name, team_width);
        let formatted = format!(
            "{marker} {:>3} {:<team_width$} {:>2} {:>+4} {:>3}",
            row.rank, short, row.played, row.gd, row.points
        );

        let style = if is_club {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else if is_rival {
            Style::default()
                .fg(Color::Magenta)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };

        lines.push(Line::from(Span::styled(
            truncate(&formatted, inner.width as usize),
            style,
        )));
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_news_panel(frame: &mut Frame, app: &App, area: Rect, now_unix: i64) {
    let mut title = format!(" Team News ({})", app.config.team);
    if app.unread_only {
        title.push_str(" · Unread");
    }
    if let Some(ref src) = app.source_filter {
        title.push_str(&format!(" · [{src}]"));
    }
    title.push(' ');
    let outer = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));

    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(6)])
        .split(inner);

    let list_area = sections[0];
    let preview_area = sections[1];
    let visible = app.visible_articles();

    if visible.is_empty() {
        let msg = if app.refreshing {
            "Fetching team news..."
        } else if app.unread_only || app.source_filter.is_some() {
            "No articles match active filters — press [u] or [s] to clear"
        } else {
            "No articles yet — press [r] to refresh"
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                msg,
                Style::default().fg(Color::DarkGray),
            ))),
            list_area,
        );
    } else {
        let total_width = list_area.width as usize;

        let items: Vec<ListItem<'static>> = visible
            .iter()
            .map(|article| {
                let is_read = app.is_read(&article.id);
                let highlighted = app.is_highlighted(article);
                let dot_span = if is_read {
                    Span::raw("  ")
                } else {
                    Span::styled("● ", Style::default().fg(Color::Green))
                };
                let star_span = if highlighted {
                    Span::styled("★ ", Style::default().fg(Color::Yellow))
                } else {
                    Span::raw("")
                };

                let source_badge = format!(" [{}]", article.source);
                let age = relative_age(article.published_unix, now_unix);
                let age_text = if age.is_empty() {
                    String::new()
                } else {
                    format!(" {age}")
                };

                let star_w = if highlighted { 2 } else { 0 };
                let reserved = 4 + star_w + source_badge.chars().count() + age_text.chars().count();
                let title_budget = total_width.saturating_sub(reserved).max(12);
                let truncated_title = truncate(&article.title, title_budget);

                let title_style = if is_read {
                    Style::default().fg(Color::DarkGray)
                } else if highlighted {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().add_modifier(Modifier::BOLD)
                };

                let line = Line::from(vec![
                    dot_span,
                    star_span,
                    Span::styled(truncated_title, title_style),
                    Span::styled(source_badge, Style::default().fg(Color::Cyan)),
                    Span::styled(age_text, Style::default().fg(Color::DarkGray)),
                ]);

                ListItem::new(line)
            })
            .collect();

        let list = List::new(items)
            .highlight_symbol("▸ ")
            .highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            );

        let mut list_state = ListState::default();
        list_state.select(Some(app.news_selected.min(visible.len() - 1)));
        frame.render_stateful_widget(list, list_area, &mut list_state);
    }

    // Multi-line summary preview panel with top border
    let preview_block = Block::default()
        .title(" Summary ")
        .borders(Borders::TOP)
        .border_style(Style::default().fg(Color::DarkGray));
    let preview_inner = preview_block.inner(preview_area);
    frame.render_widget(preview_block, preview_area);

    let max_preview_chars = preview_inner.width as usize;
    let preview_splits = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(preview_inner);

    if let Some(article) = app.selected_article() {
        let summary_text = if article.summary.trim().is_empty() {
            "No summary provided by feed — press [Enter] to read full article."
        } else {
            article.summary.as_str()
        };
        let url_text = if article.url.trim().is_empty() {
            "No URL available"
        } else {
            article.url.as_str()
        };

        frame.render_widget(
            Paragraph::new(summary_text)
                .style(Style::default().fg(Color::Gray))
                .wrap(Wrap { trim: true }),
            preview_splits[0],
        );
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate(url_text, max_preview_chars),
                Style::default().fg(Color::Blue),
            ))),
            preview_splits[1],
        );
    } else {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "Select an article to preview its summary",
                Style::default().fg(Color::DarkGray),
            ))),
            preview_inner,
        );
    }
}

fn rank_zone_color(comp: &Competition, rank: u32) -> Color {
    match comp.slug() {
        "uefa.champions" | "uefa.europa" | "uefa.europa.conf" => match rank {
            1..=8 => Color::Green,
            9..=24 => Color::Cyan,
            25.. => Color::Red,
            _ => Color::Reset,
        },
        "eng.w.1" => match rank {
            1..=3 => Color::Green,
            12.. => Color::Red,
            _ => Color::Reset,
        },
        _ => match rank {
            1..=4 => Color::Green,
            5 => Color::Blue,
            18..=20 => Color::Red,
            _ => Color::Reset,
        },
    }
}

fn format_fixture_line(
    fixture: &UpcomingFixture,
    team_terms: &[String],
    now_unix: i64,
) -> Line<'static> {
    let (venue, opponent) = fixture_opponent_venue(fixture, team_terms);
    let when = format_local_kickoff(fixture.kickoff_unix);
    let countdown = format_countdown(fixture.kickoff_unix, now_unix);

    let mut spans = vec![Span::raw("  ")];
    if let Some(tag) = venue {
        let color = if tag == "H" { Color::Green } else { Color::Cyan };
        spans.push(Span::styled(
            format!("({tag}) "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
    }
    spans.push(Span::styled(
        opponent,
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::styled(
        format!("  ·  {when} "),
        Style::default().fg(Color::Gray),
    ));
    spans.push(Span::styled(
        format!("({countdown})"),
        Style::default().fg(Color::Yellow),
    ));
    Line::from(spans)
}

fn draw_fixtures(frame: &mut Frame, app: &App, area: Rect, now_unix: i64) {
    let block = Block::default()
        .title(format!(
            " Upcoming Fixtures · {} — [j/k] Scroll · [Esc] Back ",
            app.config.team
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let team_terms = app.team_terms();
    let mut lines: Vec<Line<'static>> = Vec::new();

    for comp in app.configured_competitions() {
        lines.push(Line::from(Span::styled(
            format!("{} [{}]", comp.title(), comp.short_tag()),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )));

        let fixtures = app
            .matchday
            .as_ref()
            .and_then(|m| m.upcoming_by_comp.get(comp.slug()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        if fixtures.is_empty() {
            lines.push(Line::from(Span::styled(
                "  No upcoming fixtures scheduled",
                Style::default().fg(Color::DarkGray),
            )));
        } else {
            for fixture in fixtures.iter().take(3) {
                lines.push(format_fixture_line(fixture, &team_terms, now_unix));
            }
        }
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines).scroll((app.fixtures_scroll, 0)),
        inner,
    );
}

fn draw_comp_fixtures_panel(
    frame: &mut Frame,
    app: &App,
    comp: &Competition,
    area: Rect,
    now_unix: i64,
) {
    let block = Block::default()
        .title(format!(" Next 3 Fixtures · {} ", comp.short_tag()))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let team_terms = app.team_terms();
    let fixtures = app
        .matchday
        .as_ref()
        .and_then(|m| m.upcoming_by_comp.get(comp.slug()))
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let lines: Vec<Line<'static>> = if fixtures.is_empty() {
        vec![Line::from(Span::styled(
            "  No upcoming fixtures scheduled",
            Style::default().fg(Color::DarkGray),
        ))]
    } else {
        fixtures
            .iter()
            .take(3)
            .map(|f| format_fixture_line(f, &team_terms, now_unix))
            .collect()
    };

    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_full_table(frame: &mut Frame, app: &App, comp: &Competition, area: Rect, now_unix: i64) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(6)])
        .split(area);

    let title = format!(" {} — [Esc] Back to Dashboard ", comp.title());
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));

    let Some(table_data) = app.active_table() else {
        let inner = block.inner(sections[0]);
        frame.render_widget(block, sections[0]);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "Loading standings...",
                Style::default().fg(Color::DarkGray),
            ))),
            inner,
        );
        draw_comp_fixtures_panel(frame, app, comp, sections[1], now_unix);
        return;
    };

    let club_idx = table_data.find_team_index(&app.config.team);

    let header_cells = ["Pos", "Club", "P", "W", "D", "L", "GF", "GA", "GD", "Pts"]
        .into_iter()
        .map(|h| {
            Cell::from(h).style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
        });
    let header = Row::new(header_cells).height(1);

    let rows: Vec<Row<'static>> = table_data
        .rows
        .iter()
        .enumerate()
        .map(|(idx, row)| {
            let is_club = club_idx == Some(idx);
            let is_rival = !is_club && app.is_rival_team(row);
            let zone_color = rank_zone_color(comp, row.rank);

            let rank_style = if is_club || is_rival {
                Style::default()
                    .fg(zone_color)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(zone_color)
            };

            let row_style = if is_club {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else if is_rival {
                Style::default()
                    .fg(Color::Magenta)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            let cells = vec![
                Cell::from(format!("{:>2}", row.rank)).style(rank_style),
                Cell::from(row.name.clone()),
                Cell::from(format!("{:>2}", row.played)),
                Cell::from(format!("{:>2}", row.won)),
                Cell::from(format!("{:>2}", row.drawn)),
                Cell::from(format!("{:>2}", row.lost)),
                Cell::from(format!("{:>3}", row.gf)),
                Cell::from(format!("{:>3}", row.ga)),
                Cell::from(format!("{:>+4}", row.gd)),
                Cell::from(format!("{:>3}", row.points)),
            ];

            Row::new(cells).style(row_style)
        })
        .collect();

    let widths = [
        Constraint::Length(4),
        Constraint::Min(20),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(4),
        Constraint::Length(5),
        Constraint::Length(4),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(block)
        .row_highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");

    let mut table_state = TableState::default();
    if !table_data.rows.is_empty() {
        table_state.select(Some(app.table_selected.min(table_data.rows.len() - 1)));
    }

    frame.render_stateful_widget(table, sections[0], &mut table_state);
    draw_comp_fixtures_panel(frame, app, comp, sections[1], now_unix);
}

fn draw_stats(frame: &mut Frame, app: &App, area: Rect) {
    let outer = Block::default()
        .title(format!(" {} · Club Stats & Head-to-Head ([Esc] Back) ", app.config.team))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let Some(ref stats) = app.stats else {
        frame.render_widget(
            Paragraph::new("Loading club stats & head-to-head...")
                .style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    };

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(inner);

    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[0]);

    let render_leaders = |frame: &mut Frame,
                          title: &str,
                          list: &[crate::stats::PlayerStat],
                          is_goals: bool,
                          rect: Rect| {
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray));
        let card = block.inner(rect);
        frame.render_widget(block, rect);

        if list.is_empty() {
            frame.render_widget(
                Paragraph::new("No player stats recorded yet.")
                    .style(Style::default().fg(Color::DarkGray)),
                card,
            );
            return;
        }
        let metric = if is_goals { "G" } else { "A" };
        let mut lines = vec![Line::from(Span::styled(
            format!("  #  {:<22} {:<4} {:>4} {:>4}", "Player", "Pos", "Apps", metric),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ))];
        for (i, p) in list.iter().enumerate() {
            let val = if is_goals { p.goals } else { p.assists };
            lines.push(Line::from(vec![
                Span::styled(format!(" {:>2}  ", i + 1), Style::default().fg(Color::Yellow)),
                Span::raw(format!("{:<22} ", truncate(&p.name, 22))),
                Span::styled(format!("{:<4} ", p.position), Style::default().fg(Color::DarkGray)),
                Span::styled(format!("{:>4} ", p.appearances), Style::default().fg(Color::Gray)),
                Span::styled(
                    format!("{:>4}", val),
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        }
        frame.render_widget(Paragraph::new(lines), card);
    };

    render_leaders(frame, " Top Scorers ", &stats.top_scorers, true, top[0]);
    render_leaders(frame, " Top Assisters ", &stats.top_assisters, false, top[1]);

    let h2h_title = stats
        .head_to_head
        .as_ref()
        .map(|h| format!(" Head-to-Head · {} ({}) ", h.title, h.summary))
        .unwrap_or_else(|| " Head-to-Head ".to_string());
    let h2h_block = Block::default()
        .title(h2h_title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));
    let h2h_inner = h2h_block.inner(rows[1]);
    frame.render_widget(h2h_block, rows[1]);

    if let Some(ref h2h) = stats.head_to_head {
        if h2h.matches.is_empty() {
            frame.render_widget(
                Paragraph::new("No recent head-to-head results found.")
                    .style(Style::default().fg(Color::DarkGray)),
                h2h_inner,
            );
        } else {
            let lines: Vec<Line<'static>> = h2h
                .matches
                .iter()
                .map(|m| {
                    Line::from(vec![
                        Span::styled(format!("{:<12} ", m.date), Style::default().fg(Color::DarkGray)),
                        Span::styled(
                            format!("{} {} – {} {}", m.home_team, m.home_score, m.away_score, m.away_team),
                            Style::default().fg(Color::White),
                        ),
                    ])
                })
                .collect();
            frame.render_widget(Paragraph::new(lines), h2h_inner);
        }
    } else {
        frame.render_widget(
            Paragraph::new("No upcoming fixture head-to-head data available.")
                .style(Style::default().fg(Color::DarkGray)),
            h2h_inner,
        );
    }
}

fn draw_reader(frame: &mut Frame, app: &App, area: Rect, now_unix: i64) {
    let block = Block::default()
        .title(" Reader View ([j/k] Scroll · [o] Browser · [Esc] Back) ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(ref article) = app.reader_article else {
        frame.render_widget(
            Paragraph::new("No article selected.").style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    };

    let mut lines: Vec<Line<'static>> = vec![
        Line::from(Span::styled(
            article.title.clone(),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled(
                format!("[{}]", article.source),
                Style::default().fg(Color::Cyan),
            ),
            Span::raw("  "),
            Span::styled(
                relative_age(article.published_unix, now_unix),
                Style::default().fg(Color::DarkGray),
            ),
            Span::raw("  "),
            Span::styled(article.url.clone(), Style::default().fg(Color::Blue)),
        ]),
        Line::from(""),
    ];

    if app.reader_loading {
        lines.push(Line::from(Span::styled(
            "Fetching full readable excerpt...",
            Style::default().fg(Color::Yellow),
        )));
        lines.push(Line::from(""));
    }

    for para in &app.reader_paragraphs {
        lines.push(Line::from(para.clone()));
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .scroll((app.reader_scroll, 0)),
        inner,
    );
}

fn draw_feed_manager(frame: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .title(" Feed Manager ([Space/Enter] Toggle Default · [d] Remove Custom · [Esc] Back) ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let default_mark = if app.config.use_default_feeds { "[x]" } else { "[ ]" };
    let mut items = vec![ListItem::new(Line::from(vec![
        Span::styled(
            format!("{default_mark} Default Curated Feeds "),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "(BBC Sport, Guardian, Sky Sports, Google News)",
            Style::default().fg(Color::DarkGray),
        ),
    ]))];

    for feed in &app.config.feeds {
        let mode = if feed.filter_by_team { "team-filtered" } else { "all items" };
        items.push(ListItem::new(Line::from(vec![
            Span::styled("    ", Style::default()),
            Span::styled(feed.name.clone(), Style::default().fg(Color::White)),
            Span::styled(format!("  {}  ({mode})", feed.url), Style::default().fg(Color::DarkGray)),
        ])));
    }

    let list = List::new(items)
        .highlight_symbol("▸ ")
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        );
    let mut state = ListState::default();
    state.select(Some(app.feed_selected.min(app.config.feeds.len())));
    frame.render_stateful_widget(list, inner, &mut state);
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let hint = if matches!(app.view, ViewMode::Fixtures) {
        "[Esc/0] Dashboard  [j/k] Scroll  [r] Refresh  [q] Quit"
    } else {
        "[1-2] Tables [3] Stats [v] Fixtures [l] Line-ups [Space] Read [u] Unread [s] Source [f] Feeds [t] Team [q]"
    };

    let spans = if app.warnings.is_empty() {
        vec![Span::styled(hint, Style::default().fg(Color::DarkGray))]
    } else {
        let warning_text = format!("  ⚠ {}", app.warnings.join(" · "));
        let warn_len = warning_text.chars().count();
        let hint_budget = (area.width as usize).saturating_sub(warn_len);
        vec![
            Span::styled(
                truncate(hint, hint_budget),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                warning_text,
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
        ]
    };

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

fn draw_team_picker(frame: &mut Frame, app: &App, area: Rect) {
    let popup = centered_rect(60, 70, area);
    frame.render_widget(Clear, popup);

    let outer = Block::default()
        .title(" Choose Club ([Enter] Confirm · [Esc] Cancel) ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Yellow));
    let inner = outer.inner(popup);
    frame.render_widget(outer, popup);

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .split(inner);

    let input_block = Block::default()
        .title(" Filter ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let input = Paragraph::new(Line::from(vec![
        Span::styled("> ", Style::default().fg(Color::Yellow)),
        Span::raw(&app.team_query),
    ]))
    .block(input_block);
    frame.render_widget(input, sections[0]);

    let teams = app.filtered_picker_teams();
    if teams.is_empty() {
        let hint = if app.team_query.trim().is_empty() {
            "No clubs available".to_string()
        } else {
            format!("Press [Enter] to track \"{}\"", app.team_query.trim())
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                hint,
                Style::default().fg(Color::DarkGray),
            ))),
            sections[1],
        );
    } else {
        let items: Vec<ListItem<'static>> = teams
            .iter()
            .map(|name| {
                let style = if name.eq_ignore_ascii_case(&app.config.team) {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(Line::from(Span::styled(name.clone(), style)))
            })
            .collect();

        let list = List::new(items)
            .highlight_symbol("▸ ")
            .highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            );

        let mut list_state = ListState::default();
        list_state.select(Some(app.team_picker_selected.min(teams.len() - 1)));
        frame.render_stateful_widget(list, sections[1], &mut list_state);
    }

    let check = if app.dont_show_picker_again { "[x]" } else { "[ ]" };
    let toggle_bar = Paragraph::new(Line::from(vec![
        Span::styled(
            format!("{check} Don't show again on startup "),
            Style::default()
                .fg(if app.dont_show_picker_again {
                    Color::Green
                } else {
                    Color::Gray
                })
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "([Tab] Toggle · [t] Open anytime)",
            Style::default().fg(Color::DarkGray),
        ),
    ]))
    .block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(toggle_bar, sections[2]);
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    use super::*;
    use crate::config::Config;
    use crate::news::NewsArticle;
    use crate::standings::TeamRow;
    use crate::state::AppStateCache;

    fn sample_row(rank: u32, name: &str, short_name: &str, abbr: &str) -> TeamRow {
        TeamRow {
            team_id: rank.to_string(),
            logo_url: String::new(),
            rank,
            name: name.to_string(),
            short_name: short_name.to_string(),
            abbreviation: abbr.to_string(),
            played: 28,
            won: 18,
            drawn: 6,
            lost: 4,
            gf: 55,
            ga: 24,
            gd: 31,
            points: 60,
        }
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn truncate_handles_ascii_and_multibyte_utf8_safely() {
        assert_eq!(truncate("Arsenal", 0), "");
        assert_eq!(truncate("Arsenal", 1), "…");
        assert_eq!(truncate("Arsenal", 7), "Arsenal");
        assert_eq!(truncate("Arsenal", 4), "Ars…");
        assert_eq!(truncate("Martin Ødegaard…", 10), "Martin Ød…");
        assert_eq!(truncate("Kylian Mbappé shines", 13), "Kylian Mbapp…");
    }

    #[test]
    fn rank_zone_colors_match_competition_rules() {
        let pl = Competition::premier_league();
        let ucl = Competition::champions_league();
        assert_eq!(rank_zone_color(&pl, 1), Color::Green);
        assert_eq!(rank_zone_color(&pl, 4), Color::Green);
        assert_eq!(rank_zone_color(&pl, 5), Color::Blue);
        assert_eq!(rank_zone_color(&pl, 10), Color::Reset);
        assert_eq!(rank_zone_color(&pl, 18), Color::Red);
        assert_eq!(rank_zone_color(&pl, 20), Color::Red);

        assert_eq!(rank_zone_color(&ucl, 1), Color::Green);
        assert_eq!(rank_zone_color(&ucl, 8), Color::Green);
        assert_eq!(rank_zone_color(&ucl, 9), Color::Cyan);
        assert_eq!(rank_zone_color(&ucl, 24), Color::Cyan);
        assert_eq!(rank_zone_color(&ucl, 25), Color::Red);
    }

    #[test]
    fn draws_dashboard_full_table_and_team_picker_without_panicking() {
        let pl = CompetitionTable {
            competition: Competition::premier_league(),
            rows: vec![
                sample_row(1, "Liverpool", "Liverpool", "LIV"),
                sample_row(2, "Arsenal", "Arsenal", "ARS"),
                sample_row(3, "Manchester City", "Man City", "MCI"),
            ],
        };
        let mut tables = std::collections::BTreeMap::new();
        tables.insert("eng.1".to_string(), pl);
        let cache = AppStateCache {
            tables,
            matchday: None,
            stats: None,
            articles: vec![NewsArticle {
                id: "a1".to_string(),
                title: "Ødegaard leads Arsenal to victory".to_string(),
                url: "https://example.com/arsenal".to_string(),
                source: "BBC Sport".to_string(),
                summary: "Captain shines in North London.".to_string(),
                published_unix: Some(Utc::now().timestamp() - 600),
            }],
            last_updated_unix: Some(Utc::now().timestamp() - 120),
            read_article_ids: Default::default(),
        };

        let mut app = App::new(Config::default(), cache, false);
        app.warnings.push("UCL feed delayed".to_string());

        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).expect("create test terminal");

        // Dashboard view
        terminal.draw(|f| draw(f, &app)).expect("draw dashboard");
        let text = buffer_text(&terminal);
        assert!(text.contains("TOUCHLINE"));
        assert!(text.contains("Premier League [1]"));
        assert!(text.contains("Champions League [2]"));
        assert!(text.contains("Team News (Arsenal)"));
        assert!(text.contains("⚠ UCL feed delayed"));

        // FullTable view
        app.open_full_table(Competition::premier_league());
        terminal.draw(|f| draw(f, &app)).expect("draw full table");
        let table_text = buffer_text(&terminal);
        assert!(table_text.contains("Premier League"));
        assert!(table_text.contains("Liverpool"));

        // Team Picker modal
        app.team_picker_open = true;
        app.team_query = "Ars".to_string();
        terminal.draw(|f| draw(f, &app)).expect("draw team picker");
        let picker_text = buffer_text(&terminal);
        assert!(picker_text.contains("Choose Club"));
        assert!(picker_text.contains("> Ars"));
    }

    #[test]
    fn draws_fixtures_view_and_full_table_next_three_fixtures() {
        let now = Utc::now().timestamp();
        let pl = CompetitionTable {
            competition: Competition::premier_league(),
            rows: vec![
                sample_row(1, "Arsenal", "Arsenal", "ARS"),
                sample_row(2, "Liverpool", "Liverpool", "LIV"),
                sample_row(3, "Chelsea", "Chelsea", "CHE"),
            ],
        };
        let mut tables = std::collections::BTreeMap::new();
        tables.insert("eng.1".to_string(), pl);

        let mut upcoming_by_comp = std::collections::BTreeMap::new();
        upcoming_by_comp.insert(
            "eng.1".to_string(),
            vec![
                crate::matchday::UpcomingFixture {
                    event_id: "f1".to_string(),
                    competition: Competition::premier_league(),
                    kickoff_unix: now + 86_400 * 2,
                    home_team: "Arsenal".to_string(),
                    away_team: "Chelsea".to_string(),
                },
                crate::matchday::UpcomingFixture {
                    event_id: "f2".to_string(),
                    competition: Competition::premier_league(),
                    kickoff_unix: now + 86_400 * 7,
                    home_team: "Liverpool".to_string(),
                    away_team: "Arsenal".to_string(),
                },
            ],
        );

        let cache = AppStateCache {
            tables,
            matchday: Some(crate::matchday::MatchdayInfo {
                upcoming_by_comp,
                ..Default::default()
            }),
            stats: None,
            articles: Vec::new(),
            last_updated_unix: Some(now - 60),
            read_article_ids: Default::default(),
        };

        let mut app = App::new(Config::default(), cache, false);

        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).expect("create test terminal");

        // Fixtures view
        app.open_fixtures();
        terminal.draw(|f| draw(f, &app)).expect("draw fixtures view");
        let fixtures_text = buffer_text(&terminal);
        assert!(fixtures_text.contains("Upcoming Fixtures"));
        assert!(fixtures_text.contains("Premier League [PL]"));
        assert!(fixtures_text.contains("(H)"));
        assert!(fixtures_text.contains("Chelsea"));
        assert!(fixtures_text.contains("(A)"));
        assert!(fixtures_text.contains("Liverpool"));
        assert!(fixtures_text.contains("No upcoming fixtures scheduled"));

        // FullTable view with Next 3 Fixtures panel
        app.open_full_table(Competition::premier_league());
        terminal.draw(|f| draw(f, &app)).expect("draw full table");
        let table_text = buffer_text(&terminal);
        assert!(table_text.contains("Next 3 Fixtures · PL"));
        assert!(table_text.contains("Chelsea"));
        assert!(table_text.contains("Liverpool"));
    }
}
