use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, variable::Variable},
    scriptable::Scriptable,
};

/// Stores a randomly selected number from a half-open range.
#[action(icon = Dices, effect = TransformData, category = Random)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RandomNumber {
    #[parameter]
    pub minimum: Scriptable<f64>,

    #[parameter]
    pub maximum: Scriptable<f64>,

    #[parameter]
    pub result: Variable,
}

impl Default for RandomNumber {
    fn default() -> Self {
        Self {
            minimum: Scriptable::new_static(0.0).into(),
            maximum: Scriptable::new_static(1.0).into(),
            result: Variable::new("random_number").into(),
        }
    }
}

impl ActionSummary for RandomNumber {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            format.label("summary-minimum", self.minimum.parameter_summary(format)),
            format.label("summary-maximum", self.maximum.parameter_summary(format)),
            format.label("summary-destination", self.result.parameter_summary(format)),
        ])
    }
}

impl ActionBranches for RandomNumber {}

impl ParameterAvailability for RandomNumber {}
