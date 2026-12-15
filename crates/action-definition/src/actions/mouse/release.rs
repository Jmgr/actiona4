use serde::{Deserialize, Serialize};

use crate::{
    TranslationKey,
    actions::{
        ActionBranches, ActionSummary, MouseButton, ParameterAvailability, SummaryFormatter, action,
    },
    parameters::ParameterSummary,
    scriptable::Scriptable,
};

/// Releases a mouse button.
#[action(icon = ArrowUpFromLine, effect = ChangeState, category = Mouse)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Release {
    #[parameter]
    pub button: Scriptable<Option<MouseButton>>,
}

impl ActionSummary for Release {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.button.summarize(format, |button| match button {
            Some(button) => button.parameter_summary(format),
            None => format.resolve(TranslationKey::new("summary-last-button")),
        })
    }
}

impl ActionBranches for Release {}

impl ParameterAvailability for Release {}
