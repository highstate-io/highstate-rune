//! Remembers model choices per agent. When a session switches agents, it saves the outgoing
//! agent's current model and effort so switching back restores both.
//!
//! A draft remembers only models explicitly picked for an agent and inherits effort. For an
//! agent without a pick, it resolves the model again from the agent, configuration, recent
//! models, or first available model, in that order. Starting a session transfers the draft's
//! remembered choices.

use highstate_kit::model::ModelRef;
use serde_json::{Map, Value, json};

use super::{Effort, Pickers, Selection};

/// Fallback picker scope for pages that are neither sessions nor draft tabs (see
/// [`super::PickerHost::picker_scope`]). Each draft tab uses its own ID so tabs in the same
/// workspace can choose models independently.
pub const DRAFT: &str = "draft";

/// An agent's remembered model and whether its effort was chosen or inherited.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice { pub model: ModelRef, pub effort: Effort }

impl Choice {
    /// Serializes the choice in Desktop's `ModelChoice` format, distinguishing inherited, default, and named effort.
    fn to_json(&self) -> Value {
        let variant = match (self.effort, self.model.variant.as_str()) {
            (Effort::Inherited, _) => json!({ "type": "inherit" }),
            (Effort::Chosen, "" | "default") => json!({ "type": "default" }),
            (Effort::Chosen, name) => json!({ "type": "named", "value": name }),
        };
        json!({ "providerID": self.model.provider, "modelID": self.model.id, "variant": variant })
    }

    fn from_json(v: &Value) -> Option<Choice> {
        let (variant, effort) = match v["variant"]["type"].as_str() {
            Some("named") => (v["variant"]["value"].as_str().unwrap_or(""), Effort::Chosen),
            Some("default") => ("", Effort::Chosen),
            _ => ("", Effort::Inherited),
        };
        let model = ModelRef { id: v["modelID"].as_str()?.to_owned(), provider: v["providerID"].as_str()?.to_owned(), variant: variant.to_owned() };
        Some(Choice { model, effort })
    }
}

impl Pickers {
    /// Serializes the session's local selection, if the server has not adopted it, and each
    /// agent's remembered model choice in Desktop's storage format. Returns `None` if there
    /// is nothing to persist.
    pub fn stored(&self, scope: &str) -> Option<Value> {
        let pick = self.selections.get(scope);
        let choices: Map<String, Value> = self.choices.get(scope).into_iter().flatten().map(|(agent, c)| (agent.clone(), c.to_json())).collect();
        if pick.is_none() && choices.is_empty() {
            return None;
        }
        let mut entry = Map::new();
        if let Some(pick) = pick {
            entry.insert("agent".into(), json!(pick.agent));
            entry.insert("choice".into(), Choice { model: pick.model.clone(), effort: pick.effort }.to_json());
        }
        entry.insert("choices".into(), Value::Object(choices));
        Some(Value::Object(entry))
    }

    /// Restores the session's selection and per-agent choices from an entry produced by [`Self::stored`].
    pub fn restore(&mut self, scope: &str, entry: &Value) {
        let choices: std::collections::HashMap<String, Choice> = entry["choices"].as_object().into_iter().flatten()
            .filter_map(|(agent, c)| Some((agent.clone(), Choice::from_json(c)?))).collect();
        if !choices.is_empty() {
            self.choices.insert(scope.to_owned(), choices);
        }
        if let (Some(agent), Some(choice)) = (entry["agent"].as_str(), Choice::from_json(&entry["choice"])) {
            self.selections.insert(scope.to_owned(), Selection { model: choice.model, agent: agent.to_owned(), effort: choice.effort });
        }
    }

    /// Clears the selection and remembered agent choices for a deleted session.
    pub fn forget_session(&mut self, scope: &str) {
        self.selections.remove(scope);
        self.choices.remove(scope);
    }

    /// Remembers the model explicitly picked for this draft's agent. The draft inherits effort
    /// rather than storing the pick's variant.
    pub(crate) fn remember_draft_pick(&mut self, draft: &str, pick: &Selection) {
        let choice = Choice { model: ModelRef { variant: String::new(), ..pick.model.clone() }, effort: Effort::Inherited };
        self.choices.entry(draft.to_owned()).or_default().insert(pick.agent.clone(), choice);
    }

    /// A pick made outside the pickers (a model connected or offered in a dialog) for `scope`,
    /// a `draft`'s or a session's.
    pub fn pick(&mut self, scope: String, pick: Selection, draft: bool) {
        if draft { self.remember_draft_pick(&scope, &pick); }
        self.selections.insert(scope, pick);
    }

    /// Moves the draft's remembered model choices to the new session, including choices for inactive agents.
    pub fn promote_draft(&mut self, draft: &str, id: &str) {
        if let Some(choices) = self.choices.remove(draft).filter(|c| !c.is_empty()) {
            self.choices.insert(id.to_owned(), choices);
        }
    }

    /// The session `id` could not start and its draft `draft` is back: its agents' models with it.
    pub fn demote_session(&mut self, id: &str, draft: &str) {
        if let Some(choices) = self.choices.remove(id) {
            self.choices.insert(draft.to_owned(), choices);
        }
    }
}
