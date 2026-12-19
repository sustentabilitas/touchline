# Touchline — Herdr App Mod Recipe

A native GPUI mod for Herdr App that tracks your football club (default: Arsenal) across the **Premier League** and **UEFA Champions League**, alongside live team news with extracted article summaries from curated and custom RSS/Atom feeds.

## What It Builds

- **Placement:** Command palette overlay (`780×600`, `"place": "none"`, `"focusable": true`) opened via **Touchline: Football Tracker** (`mod.open { "name": "touchline" }`), and dockable into any custom layout.
- **Unified Dashboard:**
  - **Header bar:** Active club switcher pill (`Club: <team>`), unread count badge, sync timestamp, `+ Feed` button, `Mark Read`, `Refresh`, and overlay close button.
  - **Side-by-side League Cards:** Premier League (`eng.1`) and UEFA Champions League (`uefa.champions`) standings fetched directly from ESPN's zero-config public JSON APIs, showing your club's rank, points, W/D/L record, goal difference, and a 5-row context window around your club. Clicking either card opens the full scrollable table (20 PL / 36 UCL clubs) with qualification/relegation zone colors.
  - **Team News Panel:** Aggregates BBC Sport, The Guardian, Sky Sports (filtered by club name/short name), Google News (club query with publisher extraction), and any user-added custom RSS/Atom feeds. Each item displays its headline, extracted summary excerpt, source badge, relative age, and clickable read/unread indicator; clicking opens the article in the default browser and marks it read.
- **Persistence & Lifecycle:**
  - Zero npm dependencies — pure ESM JS (`mods/touchline/main.js`, `data.js`, `rss.js`, `mod.json`) using built-in `fetch()` and `localStorage` (`touchline:config`, `touchline:cache`, `touchline:readIds`) with stale-while-revalidate startup.
  - Respects `theme()` colors, guards `init()` with `if (checking()) return;`, and pauses its 5-minute refresh timer when `window()?.visible === false`.

## Install

Copy or symlink `mods/touchline/` into `~/.config/herdr-app/mods/touchline`, then validate with `herdr-app check ~/.config/herdr-app/mods/touchline` and open **Touchline: Football Tracker** from the command palette.
