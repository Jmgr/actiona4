use ai::{ConnectionScope, ConnectionTarget};
use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, variable::Variable},
    scriptable::Scriptable,
};

/// Generate a complete JSON value and optionally validate it against a schema.
#[action(icon = Sparkles, effect = ExternalSystem, category = Ai, timeout = true, waitable = true)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GenerateJson {
    #[parameter(translation = "action-generate-connection")]
    pub connection: ConnectionTarget,

    #[parameter(translation = "action-generate-model")]
    pub model: Scriptable<Option<String>>,

    #[parameter(translation = "action-generate-prompt")]
    pub prompt: Scriptable<String>,

    #[parameter]
    pub result: Variable,

    #[parameter(section = Advanced)]
    pub schema: Scriptable<Option<String>>,

    #[parameter(section = Advanced)]
    pub native_schema: bool,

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

impl Default for GenerateJson {
    fn default() -> Self {
        Self {
            connection: ConnectionTarget::Automatic {
                connection: ConnectionScope::Any,
            }
            .into(),
            model: Param::default(),
            prompt: Param::default(),
            result: Variable::new("json").into(),
            schema: Param::default(),
            native_schema: Param::default(),
            system_instructions: Param::default(),
            temperature: Param::default(),
            max_output_tokens: Param::default(),
            metadata: Param::default(),
        }
    }
}

impl ActionSummary for GenerateJson {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        super::summary(format, &self.connection, &self.model, &self.result)
    }
}

impl ActionBranches for GenerateJson {}
impl ParameterAvailability for GenerateJson {
    fn disabled_parameters(&self) -> Vec<&'static str> {
        // Keep a checked option editable if the user clears the schema.
        if !*self.native_schema
            && matches!(self.schema.value(), Scriptable::Static { value } if value.as_deref().is_none_or(|s| s.trim().is_empty()))
        {
            vec![self.native_schema.name()]
        } else {
            Vec::new()
        }
    }

    fn watched_parameters(&self) -> Vec<&'static str> {
        vec![self.schema.name(), self.native_schema.name()]
    }
}
