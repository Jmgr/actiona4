use ai::{ConnectionScope, ConnectionTarget};
use macros::ActionEnum;
use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{Param, variable::Variable},
    scriptable::Scriptable,
};

#[derive(ActionEnum, Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImageAspectRatio {
    #[default]
    Square,
    Landscape,
    Portrait,
    Wide,
    Tall,
    Classic,
    Vertical,
    Ultrawide,
}

/// Generate one image and store it as an Actiona Image.
#[action(icon = Sparkles, effect = ExternalSystem, category = Ai, timeout = true, waitable = true)]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GenerateImage {
    #[parameter(translation = "action-generate-connection")]
    pub connection: ConnectionTarget,

    #[parameter(translation = "action-generate-model")]
    pub model: Scriptable<Option<String>>,

    #[parameter(translation = "action-generate-prompt")]
    pub prompt: Scriptable<String>,

    #[parameter]
    pub aspect_ratio: Scriptable<ImageAspectRatio>,

    #[serde(default)]
    #[parameter]
    pub size: Scriptable<Option<String>>,

    #[serde(default)]
    #[parameter(section = Advanced)]
    pub quality: Scriptable<Option<String>>,

    #[parameter]
    pub result: Variable,

    #[serde(default)]
    #[parameter(section = Advanced, translation = "action-generate-metadata")]
    pub metadata: Variable,
}

impl Default for GenerateImage {
    fn default() -> Self {
        Self {
            connection: ConnectionTarget::Automatic {
                connection: ConnectionScope::Any,
            }
            .into(),
            model: Param::default(),
            prompt: Param::default(),
            aspect_ratio: Param::default(),
            size: Param::default(),
            quality: Param::default(),
            result: Variable::new("image").into(),
            metadata: Param::default(),
        }
    }
}

impl ActionSummary for GenerateImage {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        super::summary(format, &self.connection, &self.model, &self.result)
    }
}

impl ActionBranches for GenerateImage {}

impl GenerateImage {
    #[must_use]
    pub const fn provider(&self) -> Option<ai::Provider> {
        match self.connection.value() {
            ConnectionTarget::Provider(account) => Some(account.provider),
            ConnectionTarget::Automatic { .. } => None,
        }
    }
}

impl ParameterAvailability for GenerateImage {
    fn disabled_parameters(&self) -> Vec<&'static str> {
        match self.provider() {
            Some(ai::Provider::Gemini) => vec![self.quality.name()],
            Some(ai::Provider::OpenAi) if matches!(self.size.value(), Scriptable::Static {value:Some(size)} if !size.trim().is_empty()) =>
            {
                vec![self.aspect_ratio.name()]
            }
            _ => Vec::new(),
        }
    }

    fn watched_parameters(&self) -> Vec<&'static str> {
        vec![self.connection.name(), self.size.name()]
    }
}
