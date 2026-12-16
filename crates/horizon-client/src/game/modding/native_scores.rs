//! Scoreboard objectives and scores for server mods (`/scoreboard objectives add`,
//! `/scoreboard players set|list`).
use super::Game;
use super::api_values::TryIntoApi;
use super::native_teams::saves_intact;
use horizon_client::scoreboard as sb;
use mod_api::{ScoreError, ScoreHolder, ScoreObjective, ScoreValue};

impl Game<'_> {
    /// `Scoreboard.getObjective`: the objective's name, criteria and display name.
    pub(super) fn score_objective(&self, name: &str) -> Option<ScoreObjective> {
        if self.remote.is_some() {
            return None;
        }
        let o = self.score.board.objective(name)?;
        let shown = sb::comp_text(&o.display_name);
        // A text too deep for the API reads as its plain words rather than dropping the read.
        let display = shown
            .try_into_api()
            .unwrap_or_else(|_| mod_api::Text::literal(shown.plain()));
        Some(ScoreObjective::new(
            o.name.clone(),
            o.criteria.clone(),
            display,
        ))
    }

    /// `Scoreboard.listPlayerScores`: each holder's score on the objective, in holder order.
    pub(super) fn objective_scores(&self, name: &str) -> Vec<ScoreValue> {
        if self.remote.is_some() || self.score.board.objective(name).is_none() {
            return Vec::new();
        }
        self.score
            .board
            .list_scores(name)
            .into_iter()
            .map(|e| ScoreValue::new(e.owner, e.value))
            .collect()
    }

    /// `Scoreboard.addObjective` as `/scoreboard objectives add`: Ok(false) when it exists.
    pub(super) fn add_score_objective(
        &mut self,
        name: &str,
        criteria: &str,
        display_name: &str,
    ) -> Result<bool, ScoreError> {
        if !saves_intact(display_name) {
            return Err(ScoreError::Invalid);
        }
        self.add_objective_shown(name, criteria, sb::literal(display_name))
    }

    /// `Scoreboard.addObjective` with a text display name (`/scoreboard objectives add` with a
    /// component).
    pub(super) fn add_score_objective_text(
        &mut self,
        name: &str,
        criteria: &str,
        display_name: &mod_api::Text,
    ) -> Result<bool, ScoreError> {
        let Ok(shown) = horizon_client::api_text::to_component(display_name) else {
            return Err(ScoreError::Invalid);
        };
        // The saved scoreboard keeps the display name as its JSON string.
        if !saves_intact(&shown.to_string()) {
            return Err(ScoreError::Invalid);
        }
        self.add_objective_shown(name, criteria, shown)
    }

    fn add_objective_shown(
        &mut self,
        name: &str,
        criteria: &str,
        display_name: sb::Comp,
    ) -> Result<bool, ScoreError> {
        if self.remote.is_some() {
            return Err(ScoreError::Unavailable);
        }
        if name.is_empty()
            || name.contains(char::is_whitespace)
            || !saves_intact(name)
            || !sb::criteria_exists(criteria, &self.ui.registries)
        {
            return Err(ScoreError::Invalid);
        }
        if self.score.board.objective(name).is_some() {
            return Ok(false);
        }
        let render = sb::criteria_render_type(criteria);
        self.score
            .board
            .add_objective(name, criteria, display_name, render, false, None);
        self.sync_score_registries();
        Ok(true)
    }

    /// `ScoreAccess.set` as `/scoreboard players set`.
    pub(super) fn set_score(
        &mut self,
        objective: &str,
        holder: ScoreHolder,
        value: i32,
    ) -> Result<(), ScoreError> {
        if self.remote.is_some() {
            return Err(ScoreError::Unavailable);
        }
        let criteria = self
            .score
            .board
            .objective(objective)
            .ok_or(ScoreError::UnknownObjective)?
            .criteria
            .clone();
        if sb::criteria_read_only(&criteria) {
            return Err(ScoreError::ReadOnly);
        }
        let key = self.holder_key(&holder).ok_or(ScoreError::UnknownHolder)?;
        self.score.board.set(&key, objective, value);
        Ok(())
    }
}
