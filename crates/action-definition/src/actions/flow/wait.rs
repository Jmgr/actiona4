use macros::ActionEnum;
use serde::{Deserialize, Serialize};

use crate::{
    TranslationKey,
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, duration::DurationValue, enumeration::EnumParameterValue},
    post_run::PostRun,
    scriptable::Scriptable,
    tree::BranchKind,
};

#[derive(ActionEnum, Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WaitUnit {
    Milliseconds,
    #[default]
    Seconds,
    Minutes,
    Hours,
    Days,
}

/// Waits for a fixed duration.
#[action(
    icon = Timer,
    effect = ControlFlow,
    category = Flow,
    timeout = true,
    waitable = true
)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Wait {
    #[parameter(min = Some(0.0))]
    pub duration: Scriptable<f64>,

    #[parameter]
    pub unit: Scriptable<WaitUnit>,
}

impl Default for Wait {
    fn default() -> Self {
        Self {
            duration: Scriptable::Static { value: 500.0 }.into(),
            unit: Scriptable::Static {
                value: WaitUnit::Milliseconds,
            }
            .into(),
        }
    }
}

impl ActionSummary for Wait {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        let amount = self.duration.parameter_summary(format);
        let unit = self.unit.summarize(format, |unit| {
            format.resolve(TranslationKey::with_attribute(
                "summary-wait-unit",
                unit.variant().id,
            ))
        });
        match (amount, unit) {
            (Some(amount), Some(unit)) => format.format(
                "summary-duration",
                [("amount", amount.into()), ("unit", unit.into())],
            ),
            (amount, unit) => amount.or(unit),
        }
    }
}

impl ActionBranches for Wait {}

impl ParameterAvailability for Wait {}
