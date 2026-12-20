use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, ParameterSummary, array::Array, variable::Variable},
    scriptable::Scriptable,
};

/// Stores one randomly selected item from an array.
#[action(icon = ListFilter, effect = TransformData, category = Random)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RandomItem {
    #[parameter]
    pub array: Scriptable<Array>,

    #[parameter]
    pub result: Variable,
}

impl Default for RandomItem {
    fn default() -> Self {
        Self {
            array: Param::default(),
            result: Variable::new("random_item").into(),
        }
    }
}

impl ActionSummary for RandomItem {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            self.array.parameter_summary(format),
            format.label("summary-destination", self.result.parameter_summary(format)),
        ])
    }
}

impl ActionBranches for RandomItem {}

impl ParameterAvailability for RandomItem {}
