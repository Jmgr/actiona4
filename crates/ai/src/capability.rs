use serde::{Deserialize, Serialize};
use strum::{EnumIs, EnumIter};

use crate::Provider;

#[derive(Clone, Copy, Debug, Deserialize, EnumIter, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    TextGeneration,
    ImageGeneration,
    ImageUnderstanding,
    SpeechSynthesis,
    SpeechRecognition,
    Embeddings,
}

#[derive(Clone, Copy, Debug, EnumIs, Eq, PartialEq)]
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
