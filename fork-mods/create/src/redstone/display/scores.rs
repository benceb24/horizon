//! Scoreboard reads for the scoreboard and player-deaths sources (`ScoreboardDisplaySource`,
//! `StatTrackingDisplaySource`, `DeathCounterDisplaySource`), through the server host's
//! scoreboard calls (`Scoreboard.getObjective`, `listPlayerScores`, `addObjective`,
//! `getOrCreatePlayerScore(..).set`).

use mod_api::{ScoreHolder, ServerHost, StatType, Text};

/// `showScoreboard(objective, maxRows)`: (score, holder), best first, or the not-found line.
pub fn show(host: &mut dyn ServerHost, objective: &str, max: usize) -> Vec<(i64, Text)> {
    if host.score_objective(objective).is_none() {
        return vec![(
            404,
            Text::translate("create.display_source.scoreboard.objective_not_found", vec![Text::literal(objective)]),
        )];
    }
    sorted(host.objective_scores(objective).into_iter().map(|s| (s.value, s.holder)), max)
}

/// `listPlayerScores(..).map(..).sorted(IntAttached.comparator()).limit(maxRows)`: highest
/// first, ties in the scoreboard's order (a stable sort, as Java's).
fn sorted(scores: impl Iterator<Item = (i32, String)>, max: usize) -> Vec<(i64, Text)> {
    let mut list: Vec<(i64, Text)> = scores.map(|(v, h)| (i64::from(v), Text::literal(h))).collect();
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.truncate(max);
    list
}

/// `StatTrackingDisplaySource.provideEntries` for deaths: the `create_auto_deaths` objective
/// (a dummy one, made when missing), each online player's death count written into it, then shown.
pub fn deaths(host: &mut dyn ServerHost, max: usize) -> Vec<(i64, Text)> {
    const NAME: &str = "create_auto_deaths";
    if host.score_objective(NAME).is_none() {
        // `getObjectiveDisplayName()`: `display_source.scoreboard.objective.deaths`, translated.
        let title = Text::translate("create.display_source.scoreboard.objective.deaths", Vec::new());
        let _ = host.add_score_objective_text(NAME, "dummy", &title);
    }
    for p in host.players().server_players() {
        let Some(name) = p.name(&*host) else { continue };
        let deaths = p.stat(&*host, StatType::Custom, "minecraft:deaths").unwrap_or(0);
        let _ = host.set_score(NAME, ScoreHolder::Name(name), deaths);
    }
    show(host, NAME, max)
}

#[cfg(test)]
mod tests {
    use super::sorted;

    #[test]
    fn highest_first_ties_keep_order_then_limit() {
        let scores = [(3, "a"), (7, "b"), (3, "c"), (9, "d")].map(|(v, h)| (v, h.to_owned()));
        let out = sorted(scores.into_iter(), 3);
        let values: Vec<i64> = out.iter().map(|(v, _)| *v).collect();
        assert_eq!(values, vec![9, 7, 3]);
        assert_eq!(out[2].1, mod_api::Text::literal("a"));
    }
}
