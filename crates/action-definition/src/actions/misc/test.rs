use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, ParameterSummary, duration::DurationValue},
    post_run::PostRun,
    scriptable::Scriptable,
    tree::BranchKind,
};

/// Provides configurable behavior for action-definition and runner tests.
#[action(icon = FlaskConical, effect = ControlFlow, category = Flow)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Test {
    #[parameter]
    pub percent: Scriptable<i64>,

    #[parameter(section = Custom("action-test-simulation"))]
    pub duration: Scriptable<DurationValue>,

    #[serde(skip)]
    pub post_run: PostRun,
}

impl Default for Test {
    fn default() -> Self {
        Self {
            percent: Scriptable::Static { value: 50 }.into(),
            duration: Param::default(),
            post_run: PostRun::default(),
        }
    }
}

impl ActionSummary for Test {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        let chance = self.percent.summarize(format, |percent| {
            format.value("summary-percent", percent.to_string())
        });
        format.join([chance, self.duration.parameter_summary(format)])
    }
}

impl ActionBranches for Test {
    fn action_branches(&self) -> Vec<BranchKind> {
        vec![BranchKind::True, BranchKind::False]
    }
}

impl ParameterAvailability for Test {}
