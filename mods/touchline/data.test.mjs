import test from "node:test";
import assert from "node:assert/strict";
import { parseFeedXml, mergeAndSortArticles, relativeAge, filterArticles, matchesKeywords } from "./rss.js";
import { parseEspnStandings, findTeamIndex, contextRows } from "./data.js";
import { parseLiveMatch, parseCompletedSchedule, parseLineups, parseRivalMatches, groupUpcomingByComp, fixtureVenueAndOpponent } from "./matchday.js";
import { computeBadge, diffAlerts } from "./alerts.js";
import { extractReadableParagraphs } from "./reader.js";
import { parseRosterLeaders, parseHeadToHead } from "./stats.js";

test("parses RSS 2.0 and Atom feeds with CDATA, HTML stripping, team filtering, and deduplication", () => {
  const rss = `<rss><channel>
    <item>
      <title><![CDATA[Arsenal &amp; Arteta win derby &#39;26]]></title>
      <link>https://ex.com/1/#top</link>
      <description><![CDATA[<p>Big <b>win</b>&nbsp;away &#x21;</p>]]></description>
      <pubDate>Fri, 19 Dec 2026 10:00:00 GMT</pubDate>
    </item>
    <item>
      <title>Chelsea draw</title>
      <link>https://ex.com/2</link>
      <description>Quiet game</description>
      <pubDate>Fri, 19 Dec 2026 11:00:00 GMT</pubDate>
    </item>
  </channel></rss>`;
  const atom = `<feed>
    <entry>
      <title>Arsenal UCL preview</title>
      <link rel="alternate" href="https://ex.com/3"/>
      <updated>2026-12-19T12:00:00Z</updated>
      <summary>&lt;div&gt;Away &amp;amp; trip&lt;/div&gt;</summary>
    </entry>
  </feed>`;
  const a = parseFeedXml("BBC", rss, true, ["Arsenal"]);
  const b = parseFeedXml("Blog", atom, false, ["Arsenal"]);
  assert.equal(a.length, 1);
  assert.equal(a[0].title, "Arsenal & Arteta win derby '26");
  assert.equal(a[0].summary, "Big win away !");
  assert.equal(b.length, 1);
  assert.equal(b[0].url, "https://ex.com/3");
  const merged = mergeAndSortArticles([a, b, a]);
  assert.equal(merged.length, 2);
  assert.equal(merged[0].title, "Arsenal UCL preview");
  assert.equal(merged[1].title, "Arsenal & Arteta win derby '26");
});

test("formats relative ages accurately", () => {
  const now = 1_700_000_000;
  assert.equal(relativeAge(null, now), "");
  assert.equal(relativeAge(now - 12, now), "12s ago");
  assert.equal(relativeAge(now - 300, now), "5m ago");
  assert.equal(relativeAge(now - 7200, now), "2h ago");
  assert.equal(relativeAge(now - 3 * 86400, now), "3d ago");
});

test("parses ESPN JSON standings, matches team variants, and resolves club context window", () => {
  const sample = {
    children: [{
      standings: {
        entries: [
          { team: { displayName: "Liverpool", shortDisplayName: "Liverpool", abbreviation: "LIV" }, stats: [{ name: "rank", value: 3 }, { name: "gamesPlayed", value: 15 }, { name: "points", value: 28 }, { name: "pointDifferential", value: 8 }] },
          { team: { displayName: "Arsenal", shortDisplayName: "Arsenal", abbreviation: "ARS" }, stats: [{ name: "rank", value: 1 }, { name: "gamesPlayed", value: 15 }, { name: "points", value: 34 }, { name: "pointDifferential", value: 13 }] },
          { team: { displayName: "Manchester City", shortDisplayName: "Man City", abbreviation: "MCI" }, stats: [{ name: "rank", value: 2 }, { name: "gamesPlayed", value: 15 }, { name: "points", value: 30 }, { name: "pointDifferential", value: 10 }] },
          { team: { displayName: "Chelsea", shortDisplayName: "Chelsea", abbreviation: "CHE" }, stats: [{ name: "rank", value: 4 }, { name: "gamesPlayed", value: 15 }, { name: "points", value: 26 }, { name: "pointDifferential", value: 5 }] },
        ],
      },
    }],
  };
  const table = parseEspnStandings("PL", sample);
  assert.deepEqual(table.rows.map((r) => r.rank), [1, 2, 3, 4]);
  assert.equal(findTeamIndex(table, "arsenal"), 0);
  assert.equal(findTeamIndex(table, "Man City"), 1);
  assert.equal(findTeamIndex(table, "MCI"), 1);
  assert.equal(findTeamIndex(table, "Manchester"), 1);
  assert.equal(findTeamIndex(table, "Spurs"), -1);

  const ctxTop = contextRows(table, "ARS", 2);
  assert.equal(ctxTop.length, 2);
  assert.equal(ctxTop[0].row.abbr, "ARS");
  assert.equal(ctxTop[0].isClub, true);

  const ctxMid = contextRows(table, "LIV", 3);
  assert.deepEqual(ctxMid.map((c) => c.row.abbr), ["MCI", "LIV", "CHE"]);
  assert.equal(ctxMid[1].isClub, true);

  const ctxMissing = contextRows(table, "Spurs", 2);
  assert.deepEqual(ctxMissing.map((c) => c.row.abbr), ["ARS", "MCI"]);
  assert.equal(ctxMissing.every((c) => !c.isClub), true);
});

test("parses live match, recent form, and match lineups", () => {
  const liveJson = {
    events: [{
      id: "401",
      date: "2026-12-19T15:00Z",
      competitions: [{
        status: { type: { state: "in", shortDetail: "67'" } },
        competitors: [
          { homeAway: "home", team: { id: "359", displayName: "Arsenal", shortDisplayName: "Arsenal" }, score: "2" },
          { homeAway: "away", team: { id: "360", displayName: "Manchester United", shortDisplayName: "Man Utd" }, score: "1" },
        ],
        details: [
          { scoringPlay: true, redCard: false, clock: { displayValue: "23'" }, athletesInvolved: [{ shortName: "B. Saka" }] },
        ],
      }],
    }],
  };
  const live = parseLiveMatch("PL", liveJson, "359", "Arsenal");
  assert.equal(live.clock, "67'");
  assert.equal(live.homeScore, 2);
  assert.equal(live.events[0].player, "B. Saka");

  const schedJson = {
    events: [{
      id: "500",
      date: "2026-12-13T14:00Z",
      competitions: [{
        status: { type: { state: "post" } },
        competitors: [
          { homeAway: "home", team: { id: "359", shortDisplayName: "Arsenal" }, score: { displayValue: "4" } },
          { homeAway: "away", team: { id: "349", shortDisplayName: "Bournemouth" }, score: { displayValue: "1" } },
        ],
      }],
    }],
  };
  const form = parseCompletedSchedule("PL", schedJson, "359", "Arsenal");
  assert.equal(form.length, 1);
  assert.equal(form[0].result, "W");

  const summaryJson = {
    rosters: [{
      homeAway: "home",
      formation: "4-3-3",
      team: { id: "359", displayName: "Arsenal" },
      roster: [
        { starter: true, jersey: "22", athlete: { shortName: "D. Raya" }, position: { abbreviation: "G" } },
        { starter: false, jersey: "19", athlete: { shortName: "L. Trossard" }, position: { abbreviation: "F" } },
      ],
    }],
  };
  const lineups = parseLineups("PL", "500", "Last Match Line-ups", summaryJson);
  assert.equal(lineups.teams[0].formation, "4-3-3");
  assert.equal(lineups.teams[0].starters.length, 1);
  assert.equal(lineups.teams[0].substitutes.length, 1);
});

test("diffs kick-off, goal, full-time, breaking news alerts and dock badge", () => {
  const readIds = new Set();
  const live1 = {
    eventId: "401",
    competition: "PL",
    clock: "1'",
    homeTeam: "Arsenal",
    awayTeam: "Man Utd",
    homeScore: 0,
    awayScore: 0,
    events: [],
  };
  const live2 = {
    ...live1,
    clock: "23'",
    homeScore: 1,
    events: [{ minute: "23'", player: "B. Saka", isRedCard: false }],
  };

  // Kick-off
  const ko = diffAlerts(
    { matchday: { live: null }, articleIds: new Set(["a1"]) },
    { matchday: { live: live1 }, articles: [{ id: "a1", title: "Old" }] },
    readIds,
    "Arsenal"
  );
  assert.equal(ko.notifications.length, 1);
  assert.match(ko.notifications[0].title, /Kick-off/);
  assert.equal(ko.sound, "done");
  assert.equal(ko.badge, "0-0");

  // Goal + breaking news
  const goal = diffAlerts(
    { matchday: { live: live1 }, articleIds: new Set(["a1"]) },
    { matchday: { live: live2 }, articles: [{ id: "a2", title: "Saka strikes" }, { id: "a1", title: "Old" }] },
    readIds,
    "Arsenal"
  );
  assert.equal(goal.notifications.length, 2);
  assert.match(goal.notifications[0].title, /GOAL!/);
  assert.match(goal.notifications[1].title, /Arsenal News/);
  assert.equal(goal.badge, "1-0");

  // Full-time
  const ft = diffAlerts(
    { matchday: { live: live2 }, articleIds: new Set(["a1", "a2"]) },
    {
      matchday: {
        live: null,
        recentForm: [{ eventId: "401", opponent: "Man Utd", teamScore: 1, opponentScore: 0, result: "W" }],
      },
      articles: [{ id: "a1", title: "Old" }],
    },
    new Set(["a1"]),
    "Arsenal"
  );
  assert.equal(ft.notifications.length, 1);
  assert.match(ft.notifications[0].title, /Full Time/);
  assert.equal(ft.badge, null);
  assert.equal(computeBadge(null, [{ id: "u1" }, { id: "u2" }], new Set(["u1"])), "1");
});

test("extracts readable article paragraphs and applies unread/source/keyword filters", () => {
  const html = `
    <html><body>
      <nav><p>Navigation links that should never be extracted into reader view</p></nav>
      <p>We use cookies and privacy policy settings on this site.</p>
      <p>Arsenal confirmed Saka&rsquo;s injury update ahead of the Champions League clash.</p>
    </body></html>
  `;
  const paras = extractReadableParagraphs(html, 5);
  assert.equal(paras.length, 1);
  assert.match(paras[0], /Saka's injury update/);

  const arts = [
    { id: "1", title: "Arsenal injury update", summary: "", source: "BBC Sport" },
    { id: "2", title: "Transfer rumour mill", summary: "", source: "Sky Sports" },
    { id: "3", title: "Arsenal training report", summary: "", source: "Guardian" },
  ];
  assert.equal(matchesKeywords(arts[0], ["injury", "transfer"]), true);
  const filtered = filterArticles(arts, {
    readIds: new Set(["3"]),
    unreadOnly: true,
    sourceFilter: "BBC Sport",
    muteKeywords: ["rumour"],
  });
  assert.equal(filtered.length, 1);
  assert.equal(filtered[0].id, "1");
});

test("extracts rival matches from competition scoreboard", () => {
  const board = {
    events: [{
      id: "900",
      competitions: [{
        status: { type: { state: "in", shortDetail: "64'" } },
        competitors: [
          { homeAway: "home", team: { displayName: "Liverpool", shortDisplayName: "Liverpool" }, score: "2" },
          { homeAway: "away", team: { displayName: "Chelsea", shortDisplayName: "Chelsea" }, score: "0" },
        ],
      }],
    }],
  };
  const rivals = parseRivalMatches("PL", board, ["Liverpool", "Man City"]);
  assert.equal(rivals.length, 1);
  assert.equal(rivals[0].isLive, true);
  assert.equal(rivals[0].homeScore, 2);
  assert.equal(rivals[0].status, "64'");
});

test("parses club top scorers, assisters, and head-to-head history", () => {
  const roster = {
    athletes: [
      {
        displayName: "Bukayo Saka",
        jersey: "7",
        position: { abbreviation: "F" },
        statistics: { splits: { categories: [{ stats: [{ name: "appearances", value: 15 }, { name: "totalGoals", value: 9 }, { name: "goalAssists", value: 6 }] }] } },
      },
      {
        displayName: "Martin Odegaard",
        jersey: "8",
        position: { abbreviation: "M" },
        statistics: { splits: { categories: [{ stats: [{ name: "appearances", value: 14 }, { name: "totalGoals", value: 4 }, { name: "goalAssists", value: 8 }] }] } },
      },
    ],
  };
  const { topScorers, topAssisters } = parseRosterLeaders(roster);
  assert.equal(topScorers[0].name, "Bukayo Saka");
  assert.equal(topAssisters[0].name, "Martin Odegaard");

  const summary = {
    seasonseries: [{
      type: "head-to-head",
      title: "Arsenal vs. Manchester United",
      summary: "Series tied 2-2-1",
      events: [{
        date: "2026-01-25T16:30:00Z",
        status: "post",
        competitors: [
          { homeAway: "home", score: "2", team: { shortDisplayName: "Arsenal" } },
          { homeAway: "away", score: "1", team: { shortDisplayName: "Man Utd" } },
        ],
      }],
    }],
  };
  const h2h = parseHeadToHead(summary);
  assert.equal(h2h.summary, "Series tied 2-2-1");
  assert.equal(h2h.matches[0].homeScore, 2);
});

test("groupUpcomingByComp filters stale fixtures, sorts ascending, caps at limit, and omits empty comps", () => {
  const now = 1_700_000_000;
  const fx = (id, kickoffUnix, comp = "PL") => ({
    eventId: id,
    competition: comp,
    kickoffUnix,
    homeTeam: "Arsenal",
    awayTeam: `Opp ${id}`,
  });

  const batches = [
    [
      "eng.1",
      [
        fx("stale", now - 7201),
        fx("edge", now - 7200),
        fx("late", now + 40000),
        fx("mid", now + 20000),
        fx("soon", now + 10000),
      ],
    ],
    ["uefa.champions", [fx("ucl2", now + 30000, "UCL"), fx("ucl1", now + 5000, "UCL")]],
    ["eng.fa", []],
    ["eng.league_cup", [fx("old-cup", now - 10000, "EFL")]],
  ];

  const grouped = groupUpcomingByComp(batches, now, 3);
  assert.deepEqual(Object.keys(grouped), ["eng.1", "uefa.champions"]);
  assert.deepEqual(
    grouped["eng.1"].map((f) => f.eventId),
    ["edge", "soon", "mid"]
  );
  assert.deepEqual(
    grouped["uefa.champions"].map((f) => f.eventId),
    ["ucl1", "ucl2"]
  );
});

test("fixtureVenueAndOpponent resolves home, away, and ambiguous/unmatched fixtures", () => {
  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Arsenal", awayTeam: "Chelsea" },
      "Arsenal",
      ["Gunners"]
    ),
    { venue: "H", opponent: "Chelsea" }
  );

  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Liverpool", awayTeam: "Arsenal FC" },
      "arsenal",
      []
    ),
    { venue: "A", opponent: "Liverpool" }
  );

  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Man Utd", awayTeam: "Gunners" },
      "Arsenal",
      ["", "gunners"]
    ),
    { venue: "A", opponent: "Man Utd" }
  );

  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Chelsea", awayTeam: "Liverpool" },
      "Arsenal",
      ["Gunners"]
    ),
    { venue: null, opponent: "Chelsea vs Liverpool" }
  );

  assert.deepEqual(
    fixtureVenueAndOpponent(
      { homeTeam: "Arsenal", awayTeam: "Arsenal U21" },
      "Arsenal",
      []
    ),
    { venue: null, opponent: "Arsenal vs Arsenal U21" }
  );
});
