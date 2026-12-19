// Pure alert diffing and Dock badge computation for Herdr App Mod.

export function computeBadge(matchday, articles, readIds) {
  if (matchday?.live) {
    return `${matchday.live.homeScore}-${matchday.live.awayScore}`;
  }
  const unread = (articles ?? []).filter((a) => !readIds.has(a.id)).length;
  return unread > 0 ? String(unread) : null;
}

export function diffAlerts(prev, next, readIds, clubName) {
  const notifications = [];
  let sound = null;
  const openAction = { name: "mod.open", args: { name: "touchline" } };

  const prevLive = prev?.matchday?.live ?? null;
  const nextLive = next?.matchday?.live ?? null;

  // 1. Kick-off
  if (!prevLive && nextLive) {
    notifications.push({
      title: `Kick-off · ${nextLive.competition}`,
      body: `${nextLive.homeTeam} vs ${nextLive.awayTeam}`,
      level: "info",
      action: openAction,
    });
    sound = "done";
  }

  // 2. Goal scored during live match
  if (
    prevLive &&
    nextLive &&
    prevLive.eventId === nextLive.eventId &&
    nextLive.homeScore + nextLive.awayScore > prevLive.homeScore + prevLive.awayScore
  ) {
    const lastGoal = [...(nextLive.events ?? [])].reverse().find((e) => !e.isRedCard);
    const detail = lastGoal ? `${lastGoal.player} ${lastGoal.minute}` : nextLive.clock;
    notifications.push({
      title: `GOAL! ${nextLive.homeTeam} ${nextLive.homeScore} – ${nextLive.awayScore} ${nextLive.awayTeam}`,
      body: `${detail} · ${nextLive.competition}`,
      level: "success",
      action: openAction,
    });
    sound = "done";
  }

  // 3. Full-time result
  if (prevLive && !nextLive) {
    const finished = (next?.matchday?.recentForm ?? []).find(
      (m) => m.eventId === prevLive.eventId
    );
    const body = finished
      ? `${clubName} ${finished.teamScore} – ${finished.opponentScore} ${finished.opponent} (${finished.result})`
      : `${prevLive.homeTeam} ${prevLive.homeScore} – ${prevLive.awayScore} ${prevLive.awayTeam}`;
    notifications.push({
      title: `Full Time · ${prevLive.competition}`,
      body,
      level: finished?.result === "W" ? "success" : "info",
      action: openAction,
    });
    sound = "done";
  }

  // 4. Breaking news (only after we have seen a baseline set of article IDs)
  const prevIds = prev?.articleIds ?? new Set();
  if (prevIds.size > 0) {
    const fresh = (next?.articles ?? []).filter(
      (a) => !prevIds.has(a.id) && !readIds.has(a.id)
    );
    if (fresh.length > 0) {
      const top = fresh[0];
      const extra = fresh.length > 1 ? ` (+${fresh.length - 1} more)` : "";
      notifications.push({
        title: `${clubName} News${extra}`,
        body: top.title,
        level: "info",
        action: openAction,
      });
      sound = "done";
    }
  }

  const badge = computeBadge(next?.matchday, next?.articles, readIds);
  return { notifications, sound, badge };
}
