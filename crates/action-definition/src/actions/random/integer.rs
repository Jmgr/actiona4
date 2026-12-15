use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, variable::Variable},
    scriptable::Scriptable,
};

/// Stores a randomly selected integer from an inclusive range.
#[action(icon = Dice6, effect = TransformData, category = Random)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RandomInteger {
    #[parameter]
    pub minimum: Scriptable<i64>,

    #[parameter]
    pub maximum: Scriptable<i64>,

    #[parameter]
    pub result: Variable,
}

impl Default for RandomInteger {
    fn default() -> Self {
        Self {
            minimum: Scriptable::new_static(0).into(),
            maximum: Scriptable::new_static(100).into(),
            result: Variable::new("random_integer").into(),
        }
    }
}

impl ActionSummary for RandomInteger {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            format.label("summary-minimum", self.minimum.parameter_summary(format)),
            format.label("summary-maximum", self.maximum.parameter_summary(format)),
            format.label("summary-destination", self.result.parameter_summary(format)),
        ])
    }
}

impl ActionBranches for RandomInteger {}

impl ParameterAvailability for RandomInteger {}
