use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, source_code::SourceCode},
    scriptable::Scriptable,
};

/// Displays a snapshot of a script value until the viewer is dismissed.
#[action(icon = Eye, effect = ExternalSystem, category = Ui, timeout = true, waitable = true)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Show {
    #[parameter]
    pub value: SourceCode,

    #[parameter]
    pub title: Scriptable<Option<String>>,
}

impl ActionSummary for Show {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.value.parameter_summary(format)
    }
}

impl ActionBranches for Show {}

impl ParameterAvailability for Show {}
