//! Host method declarations; access defaults and game forwarders are generated.
#![allow(unused_variables)]
use crate::*;
/// The server host's methods of the `scoreboard` area, implemented by the game and reached through [`ServerHost`].
#[horizon_mod_api_macros::host_area]
pub trait ScoreboardServerHost {
    /// Side: server.
    /// The team `name` (`Scoreboard.getPlayerTeam`), or None when there is none, for a name that
    /// is empty or has a space, and on a client. Teams are kept with the world's scoreboard,
    /// which the server saves.
    #[access(WorldOnly)]
    fn team(&self, name: &str) -> Option<TeamRef>;
    /// Side: server.
    /// `Scoreboard.addPlayerTeam`, as `/team add`: a new team with no colour and no members.
    /// `NameTaken` when a team of that name exists; `Unavailable` on a client and for a name
    /// that is empty, has a space, or one the saved scoreboard could not keep (its modified
    /// UTF-8 form is over 65535 bytes).
    #[access(WorldOnly)]
    fn add_team(&mut self, name: &str) -> Result<TeamRef, TeamError>;
    /// Side: server.
    /// `PlayerTeam.setColor`, as `/team modify <team> color`: the team's members' names take
    /// the colour in every client from the next tick's scoreboard sync, and None (`reset`)
    /// takes it away. True when the colour changed; false for a stale team, on a client and
    /// when the team already has that colour.
    #[access(WorldOnly)]
    fn team_set_color(&mut self, team: TeamRef, color: Option<TeamColor>) -> bool;
    /// Side: server.
    /// Side: server.
    /// `PlayerTeam.setSeeFriendlyInvisibles`, as `/team modify <team> seeFriendlyInvisibles`:
    /// whether members of the team see their invisible teammates (a new team does). Clients
    /// get it with the next tick's scoreboard sync. True when it changed; false for a stale
    /// team, on a client and when the team has that value.
    #[access(WorldOnly)]
    fn team_set_see_friendly_invisibles(&mut self, team: TeamRef, on: bool) -> bool;
    /// Side: server.
    /// `Scoreboard.addPlayerToTeam`, as `/team join`: `holder` leaves the team it is on and
    /// joins `team`, in every client from the next tick's sync. Ok(false) when it is on that
    /// team already. `Stale` for a team that is gone, `UnknownHolder` for a holder the
    /// scoreboard cannot key (an empty name, one the saved scoreboard could not keep, a stale
    /// player or entity), `Unavailable` on a client.
    #[access(WorldOnly)]
    fn team_join(&mut self, team: TeamRef, holder: ScoreHolder) -> Result<bool, TeamError>;
    /// Side: server.
    /// `Scoreboard.removePlayerFromTeam`, as `/team leave`: `holder` leaves `team`. False for
    /// a stale team, a holder that is not on it, and on a client.
    #[access(WorldOnly)]
    fn team_leave(&mut self, team: TeamRef, holder: ScoreHolder) -> bool;
    /// Side: server.
    /// `Scoreboard.removePlayerTeam`, as `/team remove`: the team is gone and its members have
    /// no team. False for a stale team and on a client.
    #[access(WorldOnly)]
    fn team_remove(&mut self, team: TeamRef) -> bool;
    /// Side: server.
    /// The objective `name` of the world's scoreboard (`Scoreboard.getObjective`): its criteria
    /// and display name. None when there is none and on a client.
    #[access(WorldOnly)]
    fn score_objective(&self, name: &str) -> Option<ScoreObjective>;
    /// Side: server.
    /// Every holder's score on objective `name` (`Scoreboard.listPlayerScores`), in the
    /// scoreboard's holder order: what `/scoreboard players list` and a display board read.
    /// Empty for an unknown objective and on a client.
    #[access(WorldOnly)]
    fn objective_scores(&self, name: &str) -> Vec<ScoreValue>;
    /// Side: server.
    /// `Scoreboard.addObjective`, as `/scoreboard objectives add <name> <criteria>
    /// <display_name>`, with a plain-text display name: a new objective, saved with the world and sent to clients with the next
    /// tick's scoreboard sync. Ok(false) when an objective of that name exists (it is left as
    /// it is). `Invalid` for an unknown criteria or a name that is empty, has a space or could
    /// not be saved; `Unavailable` on a client.
    #[access(WorldOnly)]
    fn add_score_objective(
        &mut self,
        name: &str,
        criteria: &str,
        display_name: &str,
    ) -> Result<bool, ScoreError>;
    /// Side: server.
    /// `Scoreboard.addObjective` with a display name that is a whole text (colours, a
    /// translation), as `/scoreboard objectives add <name> <criteria> <display_name>` with a
    /// text component. Otherwise as [`add_score_objective`](Self::add_score_objective): Ok(false)
    /// when an objective of that name exists, `Invalid` also for a text the game cannot keep
    /// (too deep, or a saved form over 65535 bytes).
    #[access(WorldOnly)]
    #[raw_text]
    fn add_score_objective_text(
        &mut self,
        name: &str,
        criteria: &str,
        display_name: &Text,
    ) -> Result<bool, ScoreError>;
    /// Side: server.
    /// `ScoreAccess.set`, as `/scoreboard players set <holder> <objective> <value>`: the
    /// holder's score on the objective, made when missing. Clients get it with the next tick's
    /// scoreboard sync. `UnknownObjective`, `ReadOnly` for a read-only criteria (`health`),
    /// `UnknownHolder`, `Unavailable` on a client.
    #[access(WorldOnly)]
    fn set_score(
        &mut self,
        objective: &str,
        holder: ScoreHolder,
        value: i32,
    ) -> Result<(), ScoreError>;
}
