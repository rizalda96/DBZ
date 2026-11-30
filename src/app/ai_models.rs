//! The chat's model picker: list the models the chosen backend offers, and switch
//! the one in use (saved in the AI settings).

use super::ai_actions::ai_dir;
use super::ai_state::ModelList;
use super::Dbz;
use crate::worker::list_ai_models;

impl Dbz {
    pub(super) fn ai_load_models(&mut self) {
        self.ai.models = ModelList::Loading;
        list_ai_models(self.settings.ai.clone(), ai_dir(), self.ai_rt.models_tx.clone(), self.ctx().clone());
    }

    pub(super) fn ai_models_poll(&mut self) {
        while let Ok(result) = self.ai_rt.models_rx.try_recv() {
            self.ai.models = match result {
                Ok(list) => ModelList::Ready(list),
                Err(e) => ModelList::Failed(e.to_string()),
            };
        }
    }

    /// Takes effect from the next message; the conversation so far is kept.
    pub(super) fn ai_set_model(&mut self, model: String) {
        let shown = if model.is_empty() { "the default model".to_string() } else { model.clone() };
        self.settings.ai.set_model(model);
        match self.store.save_settings(&self.settings) {
            Ok(()) => self.status = format!("AI now uses {}", shown),
            Err(e) => self.status = e,
        }
    }
}
