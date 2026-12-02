//! Which effort ("variant") a model runs with when nobody chose one.
//!
//! In a draft, a model's speeds use the effort its agent or the config names for the model.
//! When one is named, the draft skips efforts saved under sibling speeds. An open session
//! checks the model itself for configured effort and considers saved efforts from all its speeds.

use highstate_kit::model::ModelRef;

use super::Pickers;

/// What a selection says about its model's effort.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effort {
    /// One was chosen, or the server names it: the model's `variant`, "" for Default.
    #[default]
    Chosen,
    /// None was chosen: the model runs with the effort saved for it, else the one its agent
    /// or the config names. The selection's `variant` is what that came to when it was kept;
    /// [`super::PickerHost::selection`] reads it again.
    Inherited,
}

impl Pickers {
    /// Returns the first nonempty effort configured for this model, checking the agent before
    /// the global config. Drafts also accept a configuration for the speed's base model.
    fn configured_effort(&self, agent: &str, key: &str, base: &str, draft: bool) -> Option<&str> {
        let names = |m: &&ModelRef| !m.variant.is_empty() && (m.key() == key || (draft && m.key() == base));
        [self.agent_models.get(agent), self.configured.as_ref()].into_iter().flatten().find(names).map(|m| m.variant.as_str())
    }

    /// The effort the model `key` runs with under `agent` when none was chosen explicitly, "" for its
    /// default: the saved one before the configured one, and only an effort the model has.
    pub(crate) fn inherited_effort(&self, agent: &str, key: &str, draft: bool) -> String {
        let Some(m) = self.models.iter().find(|m| m.key == key).filter(|m| !m.variants.is_empty()) else { return String::new() };
        let base = m.speed.as_ref().map_or_else(|| key.to_owned(), |s| format!("{}:{}", m.provider, s.base));
        let configured = self.configured_effort(agent, key, &base, draft);
        // A draft passes over a sibling speed's saved effort when one is configured.
        let saved = self.saved_effort(key, &base, !draft || configured.is_none());
        saved.or(configured).filter(|v| *v != "default" && m.variants.iter().any(|x| x.as_str() == *v)).unwrap_or_default().to_owned()
    }

    /// Reads the shared effort from `base`. Older preferences may be keyed by speed
    /// (opencode#65982), so fall back to `key`, then to sibling speeds in catalog order if
    /// `siblings` is enabled.
    fn saved_effort(&self, key: &str, base: &str, siblings: bool) -> Option<&str> {
        let saved = self.prefs.variant(base).or_else(|| self.prefs.variant(key));
        if saved.is_some() || !siblings {
            return saved;
        }
        self.models.iter()
            .filter(|m| m.speed.as_ref().is_some_and(|s| format!("{}:{}", m.provider, s.base) == base))
            .find_map(|m| self.prefs.variant(&m.key))
    }
}
