//! Scoreboard reads for the scoreboard and player-deaths sources (`ScoreboardDisplaySource`,
//! `StatTrackingDisplaySource`, `DeathCounterDisplaySource`).
//!
//! The mod API has no scoreboard: the scores are read through the console's `/scoreboard`
//! commands and their (English, vanilla) feedback, as a remote console would read them. Asked for
//! in ENGINE_REQUESTS.md (a scoreboard read API).

use mod_api::{ServerHost, StatType, Text};

/// Most score holders read per refresh (the commands run inside one tick).
const MAX_HOLDERS: usize = 64;

/// `scoreboard players list`: every tracked score holder.
fn holders(host: &mut dyn ServerHost) -> Vec<String> {
    let out = host.commands().run_command_with_output("scoreboard players list");
    let Some(line) = out.feedback.first() else { return Vec::new() };
    // "There are 2 tracked entity/entities: Alex, Steve"
    let Some((_, names)) = line.split_once(": ") else { return Vec::new() };
    names.split(", ").map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).take(MAX_HOLDERS).collect()
}

/// `scoreboard players get <holder> <objective>`: None when it has no score there.
fn score(host: &mut dyn ServerHost, holder: &str, objective: &str) -> Option<i64> {
    let out = host.commands().run_command_with_output(&format!("scoreboard players get {holder} {objective}"));
    if !out.success {
        return None;
    }
    // "<holder> has <score> [<objective>]"
    let line = out.feedback.first()?;
    let rest = line.strip_prefix(holder)?.trim_start().strip_prefix("has ")?;
    rest.split_whitespace().next()?.parse().ok()
}

fn objective_exists(host: &mut dyn ServerHost, objective: &str) -> bool {
    if objective.is_empty() || objective.contains(char::is_whitespace) {
        return false;
    }
    // `scoreboard objectives modify <objective> rendertype integer` fails for an unknown one; a
    // harmless read instead: `scoreboard players get` on a holder no-one has answers "Unknown
    // scoreboard objective" for an unknown objective, "Can't get value..." for a known one.
    let out = host.commands().run_command_with_output(&format!("scoreboard players get #create_probe {objective}"));
    !out.feedback.iter().any(|l| l.contains("Unknown scoreboard objective"))
}

/// `showScoreboard(objective, maxRows)`: (score, holder), best first, or the not-found line.
pub fn show(host: &mut dyn ServerHost, objective: &str, max: usize) -> Vec<(i64, Text)> {
    if !objective_exists(host, objective) {
        return vec![(
            404,
            Text::translate("create.display_source.scoreboard.objective_not_found", vec![Text::literal(objective)]),
        )];
    }
    let mut list: Vec<(i64, Text)> = Vec::new();
    for h in holders(host) {
        if let Some(s) = score(host, &h, objective) {
            list.push((s, Text::literal(h)));
        }
    }
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.truncate(max);
    list
}

/// `StatTrackingDisplaySource.provideEntries` for deaths: the `create_auto_deaths` objective,
/// each online player's death count written into it, then shown.
pub fn deaths(host: &mut dyn ServerHost, max: usize) -> Vec<(i64, Text)> {
    const NAME: &str = "create_auto_deaths";
    if !objective_exists(host, NAME) {
        let _ = host.commands().run_command_with_output(&format!(
            "scoreboard objectives add {NAME} dummy {{\"translate\":\"create.display_source.scoreboard.objective.deaths\"}}"
        ));
    }
    let players = host.players().server_players();
    for p in players.into_iter().take(MAX_HOLDERS) {
        let Some(name) = p.name(&*host) else { continue };
        let deaths = p.stat(&*host, StatType::Custom, "minecraft:deaths").unwrap_or(0);
        // Only a change is written (`set` tells operators in chat).
        if score(host, &name, NAME) != Some(i64::from(deaths)) {
            let _ = host.commands().run_command_with_output(&format!("scoreboard players set {name} {NAME} {deaths}"));
        }
    }
    show(host, NAME, max)
}
