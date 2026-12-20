use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, variable::Variable},
    scriptable::Scriptable,
};

/// Stores a random string assembled from a character pool.
#[action(icon = CaseSensitive, effect = TransformData, category = Random)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RandomString {
    #[parameter]
    pub length: Scriptable<u32>,

    #[parameter(section = Advanced)]
    pub characters: Scriptable<String>,

    #[parameter]
    pub result: Variable,
}

impl Default for RandomString {
    fn default() -> Self {
        Self {
            length: Scriptable::new_static(16_u32).into(),
            characters: Scriptable::new_static(
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
            )
            .into(),
            result: Variable::new("random_string").into(),
        }
    }
}

impl ActionSummary for RandomString {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            format.label("summary-length", self.length.parameter_summary(format)),
            format.label("summary-destination", self.result.parameter_summary(format)),
        ])
    }
}

impl ActionBranches for RandomString {}

impl ParameterAvailability for RandomString {}
