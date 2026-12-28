use serde::{Deserialize, Serialize};
use strum::{EnumIs, EnumIter, EnumString, IntoStaticStr};

use crate::Provider;

#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    EnumIter,
    EnumString,
    Eq,
    IntoStaticStr,
    Ord,
    PartialEq,
    PartialOrd,
    Serialize,
)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case", const_into_str)]
pub enum Capability {
    TextGeneration,
    ImageGeneration,
    ImageUnderstanding,
    SpeechSynthesis,
    SpeechRecognition,
    Embeddings,
}

#[derive(Clone, Copy, Debug, Deserialize, EnumIs, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CapabilitySupport {
    Supported,
    Unsupported,
    Unknown,
}

impl Provider {
    /// Offline integration targets. A particular model may support fewer operations.
    #[must_use]
    pub const fn capability(self, capability: Capability) -> CapabilitySupport {
        use Capability::*;
        use CapabilitySupport::*;

        match self {
            Self::OpenAi | Self::Gemini => Supported,
            Self::Anthropic => match capability {
                TextGeneration | ImageUnderstanding => Supported,
                _ => Unsupported,
            },
            Self::XAi if matches!(capability, ImageGeneration) => Supported,
            Self::Groq
            | Self::DeepSeek
            | Self::XAi
            | Self::Mistral
            | Self::OpenRouter
            | Self::LmStudio
            | Self::LlamaCpp => match capability {
                TextGeneration => Supported,
                _ => Unknown,
            },
            Self::OpenAiCompatible => Unknown,
            Self::Ollama => match capability {
                TextGeneration | ImageUnderstanding | Embeddings => Supported,
                ImageGeneration => Unknown,
                SpeechSynthesis | SpeechRecognition => Unsupported,
            },
            Self::ComfyUi => match capability {
                ImageGeneration => Supported,
                _ => Unsupported,
            },
        }
    }
}
