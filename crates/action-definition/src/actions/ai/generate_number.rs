use ai::{ConnectionScope, ConnectionTarget};
use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, variable::Variable},
    scriptable::Scriptable,
};

/// Ask a cloud text model for a single finite number and store it as a numeric variable.
#[action(icon = Sparkles, effect = ExternalSystem, category = Ai, timeout = true, waitable = true)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GenerateNumber {
    #[parameter(translation = "action-generate-connection")]
    pub connection: ConnectionTarget,

    #[parameter(translation = "action-generate-model")]
    pub model: Scriptable<Option<String>>,

    #[parameter(translation = "action-generate-prompt")]
    pub prompt: Scriptable<String>,

    #[parameter]
    pub result: Variable,

    #[parameter(section = Advanced, translation = "action-generate-system-instructions")]
    pub system_instructions: Scriptable<Option<String>>,

    #[parameter(section = Advanced, min = Some(0.0), translation = "action-generate-temperature")]
    pub temperature: Scriptable<Option<f64>>,

    #[parameter(section = Advanced, min = Some(1), translation = "action-generate-max-output-tokens")]
    pub max_output_tokens: Scriptable<Option<u32>>,

    #[serde(default)]
    #[parameter(section = Advanced, translation = "action-generate-metadata")]
    pub metadata: Variable,
}

impl Default for GenerateNumber {
    fn default() -> Self {
        Self {
            connection: ConnectionTarget::Automatic {
                connection: ConnectionScope::Any,
            }
            .into(),
            model: Param::default(),
            prompt: Param::default(),
            result: Variable::new("number").into(),
            system_instructions: Param::default(),
            temperature: Param::default(),
            max_output_tokens: Param::default(),
            metadata: Param::default(),
        }
    }
}

impl ActionSummary for GenerateNumber {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        super::summary(format, &self.connection, &self.model, &self.result)
    }
}

impl ActionBranches for GenerateNumber {}
impl ParameterAvailability for GenerateNumber {}
