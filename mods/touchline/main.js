import { View, div, image } from "gpui-kit";
import { v_flex, h_flex, InputState, Input, ScrollHandle } from "gpui-base";
import {
  theme,
  exec,
  checking,
  appHome,
  notify,
  playSound,
  setBadge,
  window as appWindow,
  props,
  closeOverlay,
} from "herdr";
import * as fs from "fs/promises";
import {
  loadConfig,
  saveConfig,
  loadCache,
  saveCache,
  loadReadIds,
  saveReadIds,
  fetchAllData,
  findTeamIndex,
  contextRows,
  competitionMeta,
  DEFAULT_COMPETITIONS,
} from "./data.js";
import { relativeAge, filterArticles, matchesKeywords } from "./rss.js";
import { formatCountdown, formatKickoff, fixtureVenueAndOpponent } from "./matchday.js";
import { computeBadge, diffAlerts } from "./alerts.js";
import { fetchArticleExcerpt } from "./reader.js";

function truncate(str, max = 64) {
  const s = String(str ?? "");
  return s.length > max ? `${s.slice(0, max - 1)}…` : s;
}

function formatGd(gd) {
  if (gd > 0) return `+${gd}`;
  return String(gd ?? 0);
}

function zoneColor(comp, rank, t) {
  if (comp === "PL") {
    if (rank <= 4) return t.done;
    if (rank === 5) return t.accent;
    if (rank >= 18) return t.blocked;
    return t.dim;
  }
  if (rank <= 8) return t.done;
  if (rank <= 24) return t.accent;
  return t.blocked;
}

function hostNameFromUrl(url) {
  try {
    const m = /^https?:\/\/([^/?#]+)/i.exec(url);
    if (m) return m[1].replace(/^www\./i, "");
  } catch {}
  return "Custom Feed";
}

async function openUrl(url) {
  if (!url) return;
  const platform = appWindow()?.platform;
  if (platform === "linux") {
    try {
      await exec("xdg-open", [url]);
    } catch {}
    return;
  }
  try {
    await exec("open", [url]);
  } catch {
    try {
      await exec("xdg-open", [url]);
    } catch {}
  }
}

export default class Touchline extends View {
  init(_props, cx) {
    this.config = loadConfig();
    this.cache = loadCache();
    this.readIds = loadReadIds();
    this.view = "dashboard";
    this.refreshing = false;
    this.warnings = [];
    this.mode = null;
    this.input = null;
    this.inputValue = "";
    this.inputFocused = false;
    this.logoRelPath = null;
    this.unreadOnly = false;
    this.sourceFilter = null;
    this.readerArticle = null;
    this.readerParagraphs = [];
    this.readerLoading = false;
    this.lastBadge = undefined;
    this.seenArticleIds = new Set((this.cache?.articles ?? []).map((a) => a.id));
    this.scroll = ScrollHandle.new();
    this.handle = cx.focus_handle();

    if (checking()) return;

    this.syncBadge();
    this.refresh(cx);
    cx.timer.every(300_000, (c) => {
      if (appWindow()?.visible === false) return;
      this.refresh(c);
    });
    cx.timer.every(45_000, (c) => {
      if (appWindow()?.visible === false) return;
      if (this.cache?.matchday?.live) this.refresh(c);
    });
  }

  async refresh(cx) {
    if (this.refreshing) return;
    this.refreshing = true;
    cx.notify();
    try {
      const prev = {
        matchday: this.cache?.matchday ?? null,
        articleIds: new Set(this.seenArticleIds),
      };
      const res = await fetchAllData(this.config, this.cache?.tables ?? {});
      this.cache = {
        tables: res.tables,
        matchday: res.matchday,
        stats: res.stats,
        articles: res.articles,
        lastUpdated: res.lastUpdated,
      };
      this.warnings = res.warnings ?? [];
      saveCache(this.cache);

      if (!checking() && this.config.alertsEnabled !== false) {
        const { notifications, sound, badge } = diffAlerts(
          prev,
          { matchday: res.matchday, articles: res.articles },
          this.readIds,
          this.config.team
        );
        for (const n of notifications) {
          try {
            notify(n);
          } catch {}
        }
        if (sound) {
          try {
            playSound(sound);
          } catch {}
        }
        this.applyBadge(badge);
      } else {
        this.applyBadge(null);
      }

      for (const a of res.articles ?? []) {
        this.seenArticleIds.add(a.id);
      }

      if (res.teamId && res.logoUrl) {
        this.ensureLogoCached(res.teamId, res.logoUrl, cx);
      }
    } catch (err) {
      this.warnings = [String(err?.message ?? err)];
    } finally {
      this.refreshing = false;
      cx.notify();
    }
  }

  applyBadge(nextBadge) {
    if (checking()) return;
    const val = nextBadge ?? null;
    if (this.lastBadge === val) return;
    this.lastBadge = val;
    try {
      setBadge(val);
    } catch {}
  }

  syncBadge() {
    if (this.config.alertsEnabled === false) {
      this.applyBadge(null);
      return;
    }
    this.applyBadge(computeBadge(this.cache?.matchday, this.cache?.articles, this.readIds));
  }

  isRivalRow(row) {
    return (this.config.rivals ?? []).slice(0, 2).some((r) => {
      const q = String(r ?? "").trim().toLowerCase();
      if (!q) return false;
      const name = String(row?.name ?? "").toLowerCase();
      const short = String(row?.shortName ?? "").toLowerCase();
      const abbr = String(row?.abbr ?? "").toLowerCase();
      return name === q || short === q || abbr === q || name.includes(q) || (short && q.includes(short));
    });
  }

  toggleAlerts(cx) {
    this.config = { ...this.config, alertsEnabled: this.config.alertsEnabled === false };
    saveConfig(this.config);
    this.syncBadge();
    cx.notify();
  }

  openReader(article, cx) {
    this.markRead(article.id, cx);
    this.readerArticle = article;
    this.readerParagraphs = article.summary?.trim() ? [article.summary.trim()] : [];
    this.readerLoading = Boolean(article.url);
    this.view = "reader";
    cx.notify();
    if (!article.url || checking()) return;
    const id = article.id;
    cx.spawn(async (c) => {
      const paras = await fetchArticleExcerpt(article.url, article.summary);
      if (this.readerArticle?.id === id) {
        this.readerParagraphs = paras;
        this.readerLoading = false;
        c.notify();
      }
    });
  }

  cycleSourceFilter(cx) {
    const sources = [
      ...new Set(
        (this.cache?.articles ?? [])
          .filter((a) => !matchesKeywords(a, this.config.muteKeywords))
          .map((a) => a.source)
          .filter(Boolean)
      ),
    ].sort();
    if (!sources.length) {
      this.sourceFilter = null;
    } else if (!this.sourceFilter) {
      this.sourceFilter = sources[0];
    } else {
      const idx = sources.indexOf(this.sourceFilter);
      this.sourceFilter = idx === -1 || idx + 1 >= sources.length ? null : sources[idx + 1];
    }
    cx.notify();
  }

  toggleDefaultFeeds(cx) {
    this.config = { ...this.config, useDefaultFeeds: !this.config.useDefaultFeeds };
    saveConfig(this.config);
    this.refresh(cx);
  }

  removeCustomFeed(index, cx) {
    const next = (this.config.customFeeds ?? []).filter((_, i) => i !== index);
    this.config = { ...this.config, customFeeds: next };
    saveConfig(this.config);
    this.refresh(cx);
  }

  ensureLogoCached(teamId, logoUrl, cx) {
    if (checking() || !teamId || !logoUrl) return;
    const rel = `data/touchline-logo-${teamId}.png`;
    if (this.logoRelPath === rel) return;
    cx.spawn(async (c) => {
      try {
        const home = appHome();
        const dir = `${home}/data`;
        const fullPath = `${home}/${rel}`;
        try {
          await fs.stat(fullPath);
        } catch {
          const resp = await fetch(logoUrl);
          if (!resp.ok) return;
          const bytes = new Uint8Array(await resp.arrayBuffer());
          await fs.mkdir(dir, { recursive: true });
          await fs.writeFile(fullPath, bytes);
        }
        this.logoRelPath = rel;
        c.notify();
      } catch {}
    });
  }

  openInput(mode, cx) {
    this.closeInput();
    this.mode = mode;
    const initial =
      mode === "team"
        ? this.config.team
        : mode === "comps"
          ? (this.config.competitions ?? DEFAULT_COMPETITIONS).join(", ")
          : mode === "rivals"
            ? (this.config.rivals ?? []).join(", ")
            : "";
    this.inputValue = initial;
    this.input = InputState.new({ value: initial });
    if (initial) {
      this.input.set_selected_range({ start: 0, end: initial.length });
    }
    this.input.on("change", (_e, c) => {
      this.inputValue = this.input ? this.input.value() : "";
      c.notify();
    });
    this.input.on("submit", (_e, c) => this.submitInput(c));
    this.input.on("focus", (_e, c) => {
      this.inputFocused = true;
      c.notify();
    });
    this.input.on("blur", (_e, c) => {
      this.inputFocused = false;
      c.notify();
    });
    this.input.focus();
    this.inputFocused = true;
    cx.notify();
  }

  closeInput(cx) {
    if (this.input) {
      try {
        this.input.blur();
      } catch {}
      try {
        this.input.release();
      } catch {}
      this.input = null;
    }
    this.mode = null;
    this.inputValue = "";
    this.inputFocused = false;
    if (cx) cx.notify();
  }

  submitInput(cx) {
    const val = (this.input ? this.input.value() : this.inputValue).trim();
    const mode = this.mode;
    if (!val) {
      this.closeInput(cx);
      return;
    }
    if (mode === "team") {
      this.config = { ...this.config, team: val };
      saveConfig(this.config);
      this.closeInput(cx);
      this.refresh(cx);
      return;
    }
    if (mode === "feed") {
      const existing = this.config.customFeeds ?? [];
      if (!existing.some((f) => f.url === val)) {
        const nextFeeds = [
          ...existing,
          { name: hostNameFromUrl(val), url: val, filterByTeam: false },
        ];
        this.config = { ...this.config, customFeeds: nextFeeds };
        saveConfig(this.config);
      }
      this.closeInput(cx);
      this.refresh(cx);
      return;
    }
    if (mode === "comps") {
      const nextComps = val
        .split(",")
        .map((s) => s.trim().toLowerCase())
        .filter(Boolean);
      if (nextComps.length > 0) {
        this.config = { ...this.config, competitions: nextComps };
        saveConfig(this.config);
      }
      this.closeInput(cx);
      this.refresh(cx);
      return;
    }
    if (mode === "rivals") {
      const nextRivals = val
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean)
        .slice(0, 2);
      this.config = { ...this.config, rivals: nextRivals };
      saveConfig(this.config);
      this.closeInput(cx);
      this.refresh(cx);
      return;
    }
    this.closeInput(cx);
  }

  unreadCount() {
    const articles = this.cache?.articles ?? [];
    let count = 0;
    for (const a of articles) {
      if (!this.readIds.has(a.id)) count += 1;
    }
    return count;
  }

  toggleRead(id, cx) {
    if (this.readIds.has(id)) {
      this.readIds.delete(id);
    } else {
      this.readIds.add(id);
    }
    saveReadIds(this.readIds);
    this.syncBadge();
    cx.notify();
  }

  markRead(id, cx) {
    if (!this.readIds.has(id)) {
      this.readIds.add(id);
      saveReadIds(this.readIds);
      this.syncBadge();
      cx.notify();
    }
  }

  markAllRead(cx) {
    const articles = this.cache?.articles ?? [];
    for (const a of articles) {
      this.readIds.add(a.id);
    }
    saveReadIds(this.readIds);
    this.syncBadge();
    cx.notify();
  }

  onKeyDown(e, cx) {
    if (e.key === "escape") {
      if (this.mode) {
        this.closeInput(cx);
        cx.stop_propagation();
        return;
      }
      if (this.view !== "dashboard") {
        this.view = "dashboard";
        cx.notify();
        cx.stop_propagation();
        return;
      }
      const p = props();
      if (p?.overlay) {
        closeOverlay(p.overlay);
        cx.stop_propagation();
      }
    }
  }

  renderButton(id, label, t, onClick, primary = false) {
    return h_flex()
      .id(id)
      .h(26)
      .px(9)
      .items_center()
      .rounded(6)
      .border_1()
      .border_color(primary ? t.solid : t.border)
      .bg(primary ? t.solid : t.raised)
      .text_color(primary ? t.solid_foreground : t.foreground)
      .text_size(11.5)
      .font_medium()
      .cursor_pointer()
      .hover((s) => s.opacity(0.85))
      .on_click(onClick)
      .child(label);
  }

  renderHeader(t) {
    const p = props() ?? {};
    const unread = this.unreadCount();
    const syncText = this.refreshing
      ? "Refreshing..."
      : this.cache?.lastUpdated
        ? `Updated ${relativeAge(this.cache.lastUpdated)}`
        : "Not synced";

    return h_flex()
      .w_full()
      .px(14)
      .py(10)
      .gap(8)
      .items_center()
      .border_b_1()
      .border_color(t.border)
      .bg(t.surface)
      .when(Boolean(this.logoRelPath), (el) =>
        el.child(image(this.logoRelPath).w(22).h(22))
      )
      .child(
        div()
          .text_size(13)
          .font_semibold()
          .text_color(t.foreground)
          .child("TOUCHLINE")
      )
      .child(
        h_flex()
          .id("tl-club-pill")
          .h(24)
          .px(8)
          .items_center()
          .rounded(12)
          .border_1()
          .border_color(t.border)
          .bg(t.raised)
          .text_size(11.5)
          .text_color(t.accent)
          .font_medium()
          .cursor_pointer()
          .hover((s) => s.opacity(0.85))
          .on_click((_e, cx) => this.openInput("team", cx))
          .child(`Club: ${this.config.team}`)
      )
      .child(
        div()
          .text_size(11.5)
          .text_color(unread > 0 ? t.accent : t.dim)
          .child(`● ${unread} unread`)
      )
      .child(
        div()
          .flex_1()
          .min_w(0)
          .text_size(11)
          .text_color(t.dim)
          .child(syncText)
      )
      .child(
        this.renderButton(
          "tl-rivals-btn",
          "Rivals",
          t,
          (_e, cx) => this.openInput("rivals", cx)
        )
      )
      .child(
        this.renderButton(
          "tl-comps-btn",
          "Comps",
          t,
          (_e, cx) => this.openInput("comps", cx)
        )
      )
      .child(
        this.renderButton(
          "tl-alerts-toggle",
          this.config.alertsEnabled === false ? "Alerts: Off" : "Alerts: On",
          t,
          (_e, cx) => this.toggleAlerts(cx)
        )
      )
      .child(
        this.renderButton("tl-stats-btn", "Stats", t, (_e, cx) => {
          this.view = "stats";
          cx.notify();
        })
      )
      .child(
        this.renderButton(
          "tl-fixtures-btn",
          "Fixtures",
          t,
          (_e, cx) => {
            this.view = "fixtures";
            cx.notify();
          },
          this.view === "fixtures"
        )
      )
      .child(
        this.renderButton("tl-feeds-mgr", "Feeds", t, (_e, cx) => {
          this.view = "feeds";
          cx.notify();
        })
      )
      .child(
        this.renderButton("tl-add-feed", "+ Feed", t, (_e, cx) =>
          this.openInput("feed", cx)
        )
      )
      .child(
        this.renderButton("tl-mark-read", "Mark Read", t, (_e, cx) =>
          this.markAllRead(cx)
        )
      )
      .child(
        this.renderButton("tl-refresh", "Refresh", t, (_e, cx) =>
          this.refresh(cx)
        )
      )
      .when(Boolean(p.overlay), (el) =>
        el.child(
          h_flex()
            .id("tl-close")
            .w(26)
            .h(26)
            .items_center()
            .justify_center()
            .rounded(6)
            .border_1()
            .border_color(t.border)
            .bg(t.raised)
            .text_size(12)
            .text_color(t.dim)
            .cursor_pointer()
            .hover((s) => s.text_color(t.foreground))
            .on_click(() => closeOverlay(p.overlay))
            .child("✕")
        )
      );
  }

  renderInputBar(t) {
    if (!this.mode || !this.input) return null;
    const label =
      this.mode === "team"
        ? "Track club:"
        : this.mode === "comps"
          ? "Competitions (e.g. eng.1, uefa.champions, eng.fa, esp.1):"
          : this.mode === "rivals"
            ? "Rival clubs (up to 2, comma-separated, e.g. Liverpool, Man City):"
            : "Add RSS/Atom feed URL:";
    return h_flex()
      .w_full()
      .px(14)
      .py(8)
      .gap(8)
      .items_center()
      .border_b_1()
      .border_color(t.border)
      .bg(t.raised)
      .child(div().text_size(11.5).text_color(t.dim).child(label))
      .child(
        Input.new(this.input)
          .flex_1()
          .min_w(0)
          .h(28)
          .px(8)
          .rounded(6)
          .border_1()
          .border_color(this.inputFocused ? t.accent : t.input)
          .bg(t.background)
          .text_size(12)
          .text_color(t.foreground)
      )
      .child(
        this.renderButton(
          "tl-input-save",
          "Save",
          t,
          (_e, cx) => this.submitInput(cx),
          true
        )
      )
      .child(
        this.renderButton("tl-input-cancel", "Cancel", t, (_e, cx) =>
          this.closeInput(cx)
        )
      );
  }

  renderWarnings(t) {
    if (!this.warnings.length) return null;
    return h_flex()
      .w_full()
      .px(14)
      .py(5)
      .border_b_1()
      .border_color(t.border)
      .bg(t.raised)
      .text_size(11)
      .text_color(t.blocked)
      .child(`Warnings: ${this.warnings.join(" · ")}`);
  }

  renderStandingsCard(id, title, comp, viewKey, table, t) {
    const idx = findTeamIndex(table, this.config.team);
    const club = idx !== -1 ? table.rows[idx] : null;
    const rows = contextRows(table, this.config.team, 5);

    const summary = club
      ? `#${club.rank} · ${club.points} pts · ${club.won}W-${club.drawn}D-${club.lost}L · GD ${formatGd(club.gd)}`
      : table?.rows?.length
        ? `${this.config.team} not in table`
        : this.refreshing
          ? "Loading standings..."
          : "No standings loaded";

    let card = v_flex()
      .id(id)
      .flex_1()
      .min_w(0)
      .p(10)
      .gap(6)
      .rounded(8)
      .border_1()
      .border_color(t.border)
      .bg(t.surface)
      .cursor_pointer()
      .hover((s) => s.border_color(t.accent))
      .on_click((_e, cx) => {
        this.view = viewKey;
        cx.notify();
      })
      .child(
        h_flex()
          .w_full()
          .items_center()
          .child(
            div()
              .flex_1()
              .text_size(12.5)
              .font_semibold()
              .text_color(t.foreground)
              .child(title)
          )
          .child(div().text_size(10.5).text_color(t.dim).child("Full table →"))
      )
      .child(
        div()
          .text_size(11.5)
          .font_medium()
          .text_color(club ? t.accent : t.dim)
          .child(summary)
      );

    if (rows.length > 0) {
      let list = v_flex().w_full().gap(2);
      for (const { row, isClub } of rows) {
        const isRival = !isClub && this.isRivalRow(row);
        list = list.child(
          h_flex()
            .w_full()
            .px(6)
            .py(3)
            .gap(6)
            .items_center()
            .rounded(4)
            .when(isClub, (el) => el.bg(t.selected))
            .when(isRival, (el) => el.bg(t.raised))
            .child(
              div()
                .w(20)
                .text_size(11)
                .font_semibold()
                .text_color(zoneColor(comp, row.rank, t))
                .child(String(row.rank))
            )
            .child(
              div()
                .flex_1()
                .min_w(0)
                .text_size(11.5)
                .text_color(isRival ? t.working : t.foreground)
                .when(isClub || isRival, (el) => el.font_semibold())
                .child(isRival ? `~ ${truncate(row.shortName, 18)}` : truncate(row.shortName, 20))
            )
            .child(
              div()
                .w(24)
                .text_size(11)
                .text_color(t.dim)
                .child(`P${row.played}`)
            )
            .child(
              div()
                .w(30)
                .text_size(11)
                .text_color(t.dim)
                .child(formatGd(row.gd))
            )
            .child(
              div()
                .w(26)
                .text_size(11.5)
                .font_semibold()
                .text_color(t.foreground)
                .child(String(row.points))
            )
        );
      }
      card = card.child(list);
    }

    return card;
  }

  renderNewsPanel(t) {
    const allArticles = this.cache?.articles ?? [];
    const articles = filterArticles(allArticles, {
      readIds: this.readIds,
      unreadOnly: this.unreadOnly,
      sourceFilter: this.sourceFilter,
      muteKeywords: this.config.muteKeywords,
    });
    let list = v_flex()
      .id("tl-news-scroll")
      .flex_1()
      .min_h(0)
      .w_full()
      .overflow_y_scrollbar()
      .track_scroll(this.scroll)
      .gap(2);

    if (articles.length === 0) {
      list = list.child(
        div()
          .p(12)
          .text_size(12)
          .text_color(t.dim)
          .child(
            this.refreshing
              ? "Fetching team news..."
              : this.unreadOnly || this.sourceFilter
                ? "No articles match active filters."
                : `No news articles matched "${this.config.team}".`
          )
      );
    } else {
      articles.forEach((article, i) => {
        const unread = !this.readIds.has(article.id);
        const highlighted = matchesKeywords(article, this.config.highlightKeywords);
        const age = relativeAge(article.publishedUnix);
        const hasSummary = Boolean(article.summary && article.summary.trim());
        list = list.child(
          v_flex()
            .id(`tl-news-${i}`)
            .w_full()
            .px(8)
            .py(6)
            .gap(3)
            .rounded(6)
            .cursor_pointer()
            .hover((s) => s.bg(t.raised))
            .on_click((_e, cx) => {
              this.markRead(article.id, cx);
              openUrl(article.url);
            })
            .child(
              h_flex()
                .w_full()
                .gap(8)
                .items_center()
                .child(
                  div()
                    .id(`tl-news-dot-${i}`)
                    .w(16)
                    .text_size(12)
                    .text_color(unread ? t.accent : t.dim)
                    .cursor_pointer()
                    .on_click((_e, cx) => {
                      cx.stop_propagation();
                      this.toggleRead(article.id, cx);
                    })
                    .child(unread ? "●" : "○")
                )
                .when(highlighted, (el) =>
                  el.child(div().text_size(11).text_color(t.working).child("★"))
                )
                .child(
                  div()
                    .flex_1()
                    .min_w(0)
                    .text_size(12)
                    .text_color(highlighted && unread ? t.working : unread ? t.foreground : t.dim)
                    .when(unread, (el) => el.font_medium())
                    .child(truncate(article.title, 70))
                )
                .child(
                  div()
                    .id(`tl-preview-${i}`)
                    .px(6)
                    .py(2)
                    .rounded(4)
                    .bg(t.raised)
                    .text_size(10.5)
                    .text_color(t.muted)
                    .cursor_pointer()
                    .hover((s) => s.text_color(t.foreground))
                    .on_click((_e, cx) => {
                      cx.stop_propagation();
                      this.openReader(article, cx);
                    })
                    .child("Preview")
                )
                .child(
                  div()
                    .text_size(10.5)
                    .text_color(t.accent)
                    .child(`[${article.source}]`)
                )
                .when(Boolean(age), (el) =>
                  el.child(div().w(44).text_size(10.5).text_color(t.dim).child(age))
                )
            )
            .when(hasSummary, (el) =>
              el.child(
                div()
                  .pl(24)
                  .text_size(11)
                  .text_color(t.muted)
                  .child(truncate(article.summary, 150))
              )
            )
        );
      });
    }

    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(10)
      .gap(6)
      .rounded(8)
      .border_1()
      .border_color(t.border)
      .bg(t.surface)
      .child(
        h_flex()
          .w_full()
          .gap(8)
          .items_center()
          .child(
            div()
              .flex_1()
              .text_size(12)
              .font_semibold()
              .text_color(t.foreground)
              .child(`TEAM NEWS · ${this.config.team}`)
          )
          .child(
            this.renderButton(
              "tl-filter-unread",
              this.unreadOnly ? "Unread ✓" : "Unread",
              t,
              (_e, cx) => {
                this.unreadOnly = !this.unreadOnly;
                cx.notify();
              },
              this.unreadOnly
            )
          )
          .child(
            this.renderButton(
              "tl-filter-source",
              this.sourceFilter ? `Source: ${this.sourceFilter}` : "Source: All",
              t,
              (_e, cx) => this.cycleSourceFilter(cx),
              Boolean(this.sourceFilter)
            )
          )
          .child(
            div()
              .text_size(11)
              .text_color(t.dim)
              .child(`${articles.length}/${allArticles.length}`)
          )
      )
      .child(list);
  }

  renderStatsView(t) {
    const stats = this.cache?.stats;
    const renderLeaderCard = (id, title, list, isGoals) =>
      v_flex()
        .id(id)
        .flex_1()
        .min_w(0)
        .p(10)
        .gap(6)
        .rounded(8)
        .border_1()
        .border_color(t.border)
        .bg(t.surface)
        .child(div().text_size(12.5).font_semibold().text_color(t.foreground).child(title))
        .children(
          list.length === 0
            ? [div().text_size(11.5).text_color(t.dim).child("No player stats recorded yet.")]
            : list.map((p, idx) =>
                h_flex()
                  .id(`${id}-${idx}`)
                  .w_full()
                  .gap(8)
                  .py(2)
                  .items_center()
                  .text_size(11.5)
                  .child(div().w(18).text_color(t.accent).font_semibold().child(`${idx + 1}`))
                  .child(div().flex_1().min_w(0).text_color(t.foreground).child(p.name))
                  .child(div().w(28).text_color(t.dim).child(p.position))
                  .child(div().w(34).text_color(t.dim).child(`${p.appearances} apps`))
                  .child(
                    div()
                      .w(28)
                      .font_semibold()
                      .text_color(t.done)
                      .child(`${isGoals ? p.goals : p.assists}${isGoals ? "G" : "A"}`)
                  )
              )
        );

    const h2h = stats?.headToHead;
    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(10)
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .items_center()
          .child(
            this.renderButton("tl-back-stats", "← Back to Dashboard", t, (_e, cx) => {
              this.view = "dashboard";
              cx.notify();
            })
          )
          .child(
            div()
              .flex_1()
              .text_size(13)
              .font_semibold()
              .text_color(t.foreground)
              .child(`${this.config.team} · Club Stats & Head-to-Head`)
          )
      )
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .child(renderLeaderCard("tl-scorers", "Top Scorers", stats?.topScorers ?? [], true))
          .child(renderLeaderCard("tl-assisters", "Top Assisters", stats?.topAssisters ?? [], false))
      )
      .child(
        v_flex()
          .flex_1()
          .min_h(0)
          .w_full()
          .p(10)
          .gap(6)
          .rounded(8)
          .border_1()
          .border_color(t.border)
          .bg(t.surface)
          .child(
            h_flex()
              .w_full()
              .justify_between()
              .child(
                div()
                  .text_size(12.5)
                  .font_semibold()
                  .text_color(t.foreground)
                  .child(h2h ? `Head-to-Head · ${h2h.title}` : "Head-to-Head")
              )
              .when(Boolean(h2h?.summary), (el) =>
                el.child(div().text_size(11.5).text_color(t.accent).child(h2h.summary))
              )
          )
          .children(
            !(h2h?.matches?.length)
              ? [div().text_size(11.5).text_color(t.dim).child("No upcoming head-to-head history available.")]
              : h2h.matches.map((m, mi) =>
                  h_flex()
                    .id(`tl-h2h-${mi}`)
                    .w_full()
                    .gap(10)
                    .py(3)
                    .text_size(12)
                    .child(div().w(90).text_color(t.dim).child(m.date))
                    .child(
                      div()
                        .flex_1()
                        .text_color(t.foreground)
                        .child(`${m.homeTeam} ${m.homeScore} – ${m.awayScore} ${m.awayTeam}`)
                    )
                )
          )
      );
  }

  renderReaderView(t) {
    const a = this.readerArticle;
    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(8)
      .child(
        h_flex()
          .w_full()
          .gap(8)
          .items_center()
          .child(
            this.renderButton("tl-back-reader", "← Back to Dashboard", t, (_e, cx) => {
              this.view = "dashboard";
              cx.notify();
            })
          )
          .child(div().flex_1().min_w(0).text_size(12).text_color(t.accent).child(a ? `[${a.source}]` : ""))
          .when(Boolean(a?.url), (el) =>
            el.child(
              this.renderButton("tl-reader-open", "Open in Browser", t, () => openUrl(a.url), true)
            )
          )
      )
      .child(
        v_flex()
          .id("tl-reader-scroll")
          .flex_1()
          .min_h(0)
          .w_full()
          .p(14)
          .gap(10)
          .rounded(8)
          .border_1()
          .border_color(t.border)
          .bg(t.surface)
          .overflow_y_scrollbar()
          .child(
            div()
              .text_size(14.5)
              .font_semibold()
              .text_color(t.foreground)
              .child(a?.title ?? "Article")
          )
          .when(this.readerLoading, (el) =>
            el.child(div().text_size(12).text_color(t.accent).child("Fetching readable excerpt..."))
          )
          .children(
            this.readerParagraphs.map((para, idx) =>
              div().id(`tl-para-${idx}`).text_size(12.5).text_color(t.muted).child(para)
            )
          )
      );
  }

  renderFeedManagerView(t) {
    const custom = this.config.customFeeds ?? [];
    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(10)
      .child(
        h_flex()
          .w_full()
          .gap(8)
          .items_center()
          .child(
            this.renderButton("tl-back-feeds", "← Back to Dashboard", t, (_e, cx) => {
              this.view = "dashboard";
              cx.notify();
            })
          )
          .child(div().flex_1().text_size(13).font_semibold().text_color(t.foreground).child("Feed Manager"))
          .child(
            this.renderButton("tl-mgr-add-feed", "+ Add Custom Feed", t, (_e, cx) => {
              this.view = "dashboard";
              this.openInput("feed", cx);
            }, true)
          )
      )
      .child(
        v_flex()
          .flex_1()
          .min_h(0)
          .w_full()
          .p(12)
          .gap(8)
          .rounded(8)
          .border_1()
          .border_color(t.border)
          .bg(t.surface)
          .child(
            h_flex()
              .w_full()
              .justify_between()
              .items_center()
              .pb(8)
              .border_b_1()
              .border_color(t.border)
              .child(
                v_flex()
                  .gap(2)
                  .child(div().text_size(12.5).font_semibold().text_color(t.foreground).child("Default Curated Feeds"))
                  .child(div().text_size(11).text_color(t.dim).child("BBC Sport, The Guardian, Sky Sports & Google News"))
              )
              .child(
                this.renderButton(
                  "tl-toggle-default-feeds",
                  this.config.useDefaultFeeds ? "Enabled ✓" : "Disabled",
                  t,
                  (_e, cx) => this.toggleDefaultFeeds(cx),
                  this.config.useDefaultFeeds
                )
              )
          )
          .child(div().text_size(11.5).font_semibold().text_color(t.dim).child(`Custom Feeds (${custom.length})`))
          .children(
            custom.length === 0
              ? [div().text_size(12).text_color(t.dim).child("No custom feeds added yet.")]
              : custom.map((f, idx) =>
                  h_flex()
                    .id(`tl-custom-feed-${idx}`)
                    .w_full()
                    .justify_between()
                    .items_center()
                    .p(8)
                    .rounded(6)
                    .bg(t.raised)
                    .child(
                      v_flex()
                        .flex_1()
                        .min_w(0)
                        .gap(2)
                        .child(div().text_size(12).font_semibold().text_color(t.foreground).child(f.name))
                        .child(div().text_size(11).text_color(t.dim).child(f.url))
                    )
                    .child(
                      this.renderButton(`tl-rm-feed-${idx}`, "Remove", t, (_e, cx) =>
                        this.removeCustomFeed(idx, cx)
                      )
                    )
                )
          )
      );
  }

  renderMatchdayBanner(t) {
    const md = this.cache?.matchday;
    const isLive = Boolean(md?.live);
    let infoEl;

    if (!md) {
      infoEl = div()
        .flex_1()
        .min_w(0)
        .text_size(11.5)
        .text_color(t.dim)
        .child("Loading matchday, fixtures & form...");
    } else if (md.live) {
      const live = md.live;
      const notes = (live.events ?? [])
        .slice(0, 4)
        .map((e) => `${e.isRedCard ? "🟥" : "⚽"} ${e.player} ${e.minute}`)
        .join(", ");
      infoEl = h_flex()
        .flex_1()
        .min_w(0)
        .gap(8)
        .items_center()
        .child(div().text_size(11.5).font_semibold().text_color(t.blocked).child(`● LIVE ${live.clock}`))
        .child(
          div()
            .text_size(12)
            .font_semibold()
            .text_color(t.foreground)
            .child(`${live.homeTeam} ${live.homeScore} – ${live.awayScore} ${live.awayTeam} [${live.competition}]`)
        )
        .when(Boolean(notes), (el) =>
          el.child(div().flex_1().min_w(0).text_size(11).text_color(t.muted).child(truncate(notes, 48)))
        );
    } else if (md.nextFixture) {
      const nf = md.nextFixture;
      const cd = formatCountdown(nf.kickoffUnix);
      const when = formatKickoff(nf.kickoffUnix);
      infoEl = h_flex()
        .flex_1()
        .min_w(0)
        .gap(6)
        .items_center()
        .child(div().text_size(11.5).font_semibold().text_color(t.accent).child("Next:"))
        .child(
          div()
            .text_size(12)
            .font_semibold()
            .text_color(t.foreground)
            .child(`${nf.homeTeam} vs ${nf.awayTeam}`)
        )
        .child(
          div()
            .text_size(11)
            .text_color(t.dim)
            .child(`· ${when} (${cd}) [${nf.competition}]`)
        );
    } else {
      infoEl = div()
        .flex_1()
        .min_w(0)
        .text_size(11.5)
        .text_color(t.dim)
        .child("No upcoming PL/UCL fixture found");
    }

    const form = md?.recentForm ?? [];
    const formPill = (m, i) =>
      div()
        .id(`tl-form-${i}`)
        .px(5)
        .py(1)
        .rounded(4)
        .bg(t.raised)
        .text_size(10.5)
        .font_semibold()
        .text_color(m.result === "W" ? t.done : m.result === "D" ? t.working : t.blocked)
        .child(m.result);

    const rivalMatches = md?.rivalMatches ?? [];

    return v_flex()
      .w_full()
      .px(10)
      .py(7)
      .gap(6)
      .rounded(8)
      .border_1()
      .border_color(isLive ? t.blocked : t.border)
      .bg(t.surface)
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .items_center()
          .child(infoEl)
          .when(form.length > 0, (el) =>
            el.child(
              h_flex()
                .gap(4)
                .items_center()
                .child(div().text_size(10.5).text_color(t.dim).child("Form:"))
                .children(form.map(formPill))
            )
          )
          .child(
            this.renderButton("tl-lineups-btn", "Line-ups", t, (_e, cx) => {
              this.view = "lineups";
              cx.notify();
            })
          )
      )
      .when(rivalMatches.length > 0, (el) =>
        el.child(
          h_flex()
            .w_full()
            .gap(10)
            .items_center()
            .text_size(11)
            .child(div().font_semibold().text_color(t.working).child("Rivals:"))
            .children(
              rivalMatches.map((rm, ri) =>
                div()
                  .id(`tl-rival-match-${ri}`)
                  .text_color(rm.isLive ? t.working : t.muted)
                  .child(
                    `${rm.homeTeam} ${rm.homeScore}–${rm.awayScore} ${rm.awayTeam} (${rm.status})`
                  )
              )
            )
        )
      );
  }

  renderLineupsView(t) {
    const lineups = this.cache?.matchday?.lineups;
    const clubLower = (this.config.team ?? "").toLowerCase();

    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(8)
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .items_center()
          .child(
            this.renderButton("tl-back-lineups", "← Back to Dashboard", t, (_e, cx) => {
              this.view = "dashboard";
              cx.notify();
            })
          )
          .child(
            div()
              .flex_1()
              .text_size(13)
              .font_semibold()
              .text_color(t.foreground)
              .child(lineups ? `${lineups.label} · ${lineups.competition}` : "Match Line-ups")
          )
      )
      .child(
        !lineups
          ? div()
              .p(14)
              .rounded(8)
              .border_1()
              .border_color(t.border)
              .bg(t.surface)
              .text_size(12)
              .text_color(t.dim)
              .child("No line-ups available yet. Check back ~60 minutes before kick-off.")
          : h_flex()
              .flex_1()
              .min_h(0)
              .w_full()
              .gap(10)
              .children(
                (lineups.teams ?? []).slice(0, 2).map((team, idx) => {
                  const isClub =
                    team.teamName.toLowerCase().includes(clubLower) ||
                    clubLower.includes(team.teamName.toLowerCase());
                  const subs = (team.substitutes ?? [])
                    .map((s) => `#${s.jersey} ${s.name}`)
                    .join(" · ");
                  return v_flex()
                    .id(`tl-xi-${idx}`)
                    .flex_1()
                    .min_h(0)
                    .p(10)
                    .gap(4)
                    .rounded(8)
                    .border_1()
                    .border_color(isClub ? t.accent : t.border)
                    .bg(t.surface)
                    .overflow_y_scrollbar()
                    .child(
                      h_flex()
                        .w_full()
                        .justify_between()
                        .pb(4)
                        .border_b_1()
                        .border_color(t.border)
                        .child(
                          div()
                            .text_size(12.5)
                            .font_semibold()
                            .text_color(isClub ? t.accent : t.foreground)
                            .child(team.teamName)
                        )
                        .when(Boolean(team.formation), (el) =>
                          el.child(div().text_size(11).text_color(t.dim).child(team.formation))
                        )
                    )
                    .children(
                      (team.starters ?? []).map((p, pi) =>
                        h_flex()
                          .id(`tl-xi-${idx}-${pi}`)
                          .gap(8)
                          .py(2)
                          .text_size(11.5)
                          .child(div().w(22).text_color(t.accent).font_semibold().child(p.jersey))
                          .child(div().w(34).text_color(t.dim).child(p.position))
                          .child(div().flex_1().min_w(0).text_color(t.foreground).child(p.name))
                      )
                    )
                    .when(Boolean(subs), (el) =>
                      el.child(
                        v_flex()
                          .pt(8)
                          .gap(2)
                          .child(div().text_size(10.5).font_semibold().text_color(t.dim).child("Substitutes"))
                          .child(div().text_size(11).text_color(t.muted).child(subs))
                      )
                    );
                })
              )
      );
  }

  renderDashboard(t) {
    const comps = (this.config.competitions ?? DEFAULT_COMPETITIONS).filter(
      (slug) => competitionMeta(slug).hasStandings
    );
    const visible = (comps.length ? comps : DEFAULT_COMPETITIONS).slice(0, 3);
    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(10)
      .child(this.renderMatchdayBanner(t))
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .children(
            visible.map((slug) => {
              const meta = competitionMeta(slug);
              return this.renderStandingsCard(
                `tl-card-${slug}`,
                meta.title,
                meta.tag,
                `table:${slug}`,
                this.cache?.tables?.[slug],
                t
              );
            })
          )
      )
      .child(this.renderNewsPanel(t));
  }

  teamTerms() {
    const terms = [];
    if (this.config?.team) terms.push(this.config.team);
    for (const table of Object.values(this.cache?.tables ?? {})) {
      const idx = findTeamIndex(table, this.config.team);
      if (idx !== -1) {
        const row = table.rows[idx];
        if (row?.shortName) terms.push(row.shortName);
        if (row?.name) terms.push(row.name);
      }
    }
    return terms;
  }

  renderFixtureList(idPrefix, fixtures, t) {
    const list = (fixtures ?? []).slice(0, 3);
    if (list.length === 0) {
      return [
        div()
          .text_size(11.5)
          .text_color(t.dim)
          .child("No upcoming fixtures scheduled"),
      ];
    }
    const terms = this.teamTerms();
    return list.map((f, idx) => {
      const { venue, opponent } = fixtureVenueAndOpponent(f, this.config.team, terms);
      const when = formatKickoff(f.kickoffUnix);
      const cd = formatCountdown(f.kickoffUnix);
      return h_flex()
        .id(`${idPrefix}-${idx}`)
        .w_full()
        .gap(8)
        .py(3)
        .items_center()
        .when(Boolean(venue), (el) =>
          el.child(
            div()
              .w(28)
              .text_size(11)
              .font_semibold()
              .text_color(venue === "H" ? t.done : t.accent)
              .child(`(${venue})`)
          )
        )
        .child(
          div()
            .flex_1()
            .min_w(0)
            .text_size(12)
            .font_medium()
            .text_color(t.foreground)
            .child(opponent)
        )
        .child(div().text_size(11).text_color(t.dim).child(when))
        .child(div().text_size(11).font_semibold().text_color(t.accent).child(`(${cd})`));
    });
  }

  renderFixturesView(t) {
    const comps =
      this.config.competitions?.length > 0
        ? this.config.competitions
        : DEFAULT_COMPETITIONS;
    const byComp = this.cache?.matchday?.upcomingByComp ?? {};

    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(8)
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .items_center()
          .child(
            this.renderButton("tl-back-fixtures", "← Back to Dashboard", t, (_e, cx) => {
              this.view = "dashboard";
              cx.notify();
            })
          )
          .child(
            div()
              .flex_1()
              .text_size(13)
              .font_semibold()
              .text_color(t.foreground)
              .child(`${this.config.team} · Upcoming Fixtures`)
          )
      )
      .child(
        v_flex()
          .id("tl-fixtures-scroll")
          .flex_1()
          .min_h(0)
          .w_full()
          .overflow_y_scrollbar()
          .track_scroll(this.scroll)
          .gap(8)
          .children(
            comps.map((slug) => {
              const meta = competitionMeta(slug);
              const fixtures = byComp[slug] ?? [];
              const countLabel =
                fixtures.length > 0 ? `Next ${Math.min(3, fixtures.length)}` : "None";
              return v_flex()
                .id(`tl-fix-comp-${slug}`)
                .w_full()
                .p(10)
                .gap(4)
                .rounded(8)
                .border_1()
                .border_color(t.border)
                .bg(t.surface)
                .child(
                  h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .pb(4)
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                      div()
                        .text_size(12.5)
                        .font_semibold()
                        .text_color(t.foreground)
                        .child(`${meta.title} [${meta.tag}]`)
                    )
                    .child(div().text_size(11).text_color(t.dim).child(countLabel))
                )
                .children(this.renderFixtureList(`tl-fix-${slug}`, fixtures, t));
            })
          )
      );
  }

  renderFullTable(slug, comp, title, table, t) {
    const rows = table?.rows ?? [];
    const clubIdx = findTeamIndex(table, this.config.team);
    const legend =
      comp === "PL"
        ? "Top 4: UCL · 5th: UEL · 18-20: Relegation"
        : "Top 8: R16 · 9-24: Playoffs · 25+: Out";

    let body = v_flex()
      .id(`tl-table-scroll-${comp}`)
      .flex_1()
      .min_h(0)
      .w_full()
      .overflow_y_scrollbar()
      .track_scroll(this.scroll)
      .gap(2);

    if (rows.length === 0) {
      body = body.child(
        div()
          .p(14)
          .text_size(12)
          .text_color(t.dim)
          .child(this.refreshing ? "Loading standings..." : "No standings available.")
      );
    } else {
      rows.forEach((row, i) => {
        const isClub = i === clubIdx;
        const isRival = !isClub && this.isRivalRow(row);
        body = body.child(
          h_flex()
            .id(`tl-row-${comp}-${row.rank}`)
            .w_full()
            .px(8)
            .py(5)
            .gap(6)
            .items_center()
            .rounded(5)
            .when(isClub, (el) => el.bg(t.selected))
            .when(isRival, (el) => el.bg(t.raised))
            .child(
              div()
                .w(26)
                .text_size(11.5)
                .font_semibold()
                .text_color(zoneColor(comp, row.rank, t))
                .child(String(row.rank))
            )
            .child(
              div()
                .flex_1()
                .min_w(0)
                .text_size(12)
                .text_color(isRival ? t.working : t.foreground)
                .when(isClub || isRival, (el) => el.font_semibold())
                .child(isRival ? `~ ${row.name}` : row.name)
            )
            .child(div().w(28).text_size(11.5).text_color(t.dim).child(String(row.played)))
            .child(div().w(28).text_size(11.5).text_color(t.dim).child(String(row.won)))
            .child(div().w(28).text_size(11.5).text_color(t.dim).child(String(row.drawn)))
            .child(div().w(28).text_size(11.5).text_color(t.dim).child(String(row.lost)))
            .child(div().w(30).text_size(11.5).text_color(t.dim).child(String(row.gf)))
            .child(div().w(30).text_size(11.5).text_color(t.dim).child(String(row.ga)))
            .child(div().w(34).text_size(11.5).text_color(t.dim).child(formatGd(row.gd)))
            .child(
              div()
                .w(34)
                .text_size(12)
                .font_semibold()
                .text_color(t.foreground)
                .child(String(row.points))
            )
        );
      });
    }

    return v_flex()
      .flex_1()
      .min_h(0)
      .w_full()
      .p(12)
      .gap(8)
      .child(
        h_flex()
          .w_full()
          .gap(10)
          .items_center()
          .child(
            this.renderButton(
              "tl-back-dashboard",
              "← Back to Dashboard",
              t,
              (_e, cx) => {
                this.view = "dashboard";
                cx.notify();
              }
            )
          )
          .child(
            div()
              .flex_1()
              .text_size(13)
              .font_semibold()
              .text_color(t.foreground)
              .child(title)
          )
          .child(div().text_size(11).text_color(t.dim).child(legend))
      )
      .child(
        v_flex()
          .id(`tl-tbl-fix-card-${slug}`)
          .w_full()
          .px(10)
          .py(7)
          .gap(3)
          .rounded(8)
          .border_1()
          .border_color(t.border)
          .bg(t.surface)
          .child(
            div()
              .text_size(10.5)
              .font_semibold()
              .text_color(t.dim)
              .child(`NEXT 3 FIXTURES · ${comp}`)
          )
          .children(
            this.renderFixtureList(
              `tl-tbl-fix-${slug}`,
              this.cache?.matchday?.upcomingByComp?.[slug] ?? [],
              t
            )
          )
      )
      .child(
        v_flex()
          .flex_1()
          .min_h(0)
          .w_full()
          .p(8)
          .gap(4)
          .rounded(8)
          .border_1()
          .border_color(t.border)
          .bg(t.surface)
          .child(
            h_flex()
              .w_full()
              .px(8)
              .py(4)
              .gap(6)
              .border_b_1()
              .border_color(t.border)
              .text_size(11)
              .font_semibold()
              .text_color(t.dim)
              .child(div().w(26).child("#"))
              .child(div().flex_1().min_w(0).child("Club"))
              .child(div().w(28).child("P"))
              .child(div().w(28).child("W"))
              .child(div().w(28).child("D"))
              .child(div().w(28).child("L"))
              .child(div().w(30).child("GF"))
              .child(div().w(30).child("GA"))
              .child(div().w(34).child("GD"))
              .child(div().w(34).child("Pts"))
          )
          .child(body)
      );
  }

  render() {
    const t = theme();
    const inputBar = this.renderInputBar(t);
    const warnBar = this.renderWarnings(t);

    let root = v_flex()
      .id("touchline-root")
      .track_focus(this.handle)
      .on_key_down((e, cx) => this.onKeyDown(e, cx))
      .size_full()
      .min_h(0)
      .min_w(0)
      .bg(t.background)
      .text_color(t.foreground)
      .child(this.renderHeader(t));

    if (inputBar) root = root.child(inputBar);
    if (warnBar) root = root.child(warnBar);

    if (this.view.startsWith("table:")) {
      const slug = this.view.slice("table:".length);
      const meta = competitionMeta(slug);
      root = root.child(
        this.renderFullTable(
          slug,
          meta.tag,
          `${meta.title} Standings`,
          this.cache?.tables?.[slug],
          t
        )
      );
    } else if (this.view === "lineups") {
      root = root.child(this.renderLineupsView(t));
    } else if (this.view === "stats") {
      root = root.child(this.renderStatsView(t));
    } else if (this.view === "fixtures") {
      root = root.child(this.renderFixturesView(t));
    } else if (this.view === "reader") {
      root = root.child(this.renderReaderView(t));
    } else if (this.view === "feeds") {
      root = root.child(this.renderFeedManagerView(t));
    } else {
      root = root.child(this.renderDashboard(t));
    }

    return root;
  }
}
