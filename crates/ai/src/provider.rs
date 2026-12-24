use serde::{Deserialize, Serialize};
use strum::{EnumIs, EnumIter, EnumString, IntoStaticStr};

/// API families have stable identifiers independent of their display names.
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    EnumIter,
    EnumString,
    Eq,
    Hash,
    IntoStaticStr,
    Ord,
    PartialEq,
    PartialOrd,
    Serialize,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase", const_into_str)]
pub enum Provider {
    OpenAi,
    Anthropic,
    Gemini,
    #[serde(rename = "openai-compatible")]
    #[strum(serialize = "openai-compatible")]
    OpenAiCompatible,
    Ollama,
    ComfyUi,
}

#[derive(Clone, Copy, Debug, EnumIs, Eq, PartialEq)]
pub enum Authentication {
    ApiKeyRequired,
    ApiKeyOptional,
}

impl Provider {
    #[must_use]
    pub const fn id(self) -> &'static str {
        self.into_str()
    }

    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic Claude",
            Self::Gemini => "Google Gemini",
            Self::OpenAiCompatible => "OpenAI-compatible",
            Self::Ollama => "Ollama",
            Self::ComfyUi => "ComfyUI",
        }
    }

    /// Base URL. Provider clients will supply their own API routes and versions.
    #[must_use]
    pub const fn default_endpoint(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/"),
            Self::Anthropic => Some("https://api.anthropic.com/"),
            Self::Gemini => Some("https://generativelanguage.googleapis.com/"),
            Self::OpenAiCompatible => None,
            Self::Ollama => Some("http://localhost:11434/"),
            Self::ComfyUi => Some("http://localhost:8188/"),
        }
    }

    #[must_use]
    pub const fn configurable_endpoint(self) -> bool {
        matches!(self, Self::OpenAiCompatible | Self::Ollama | Self::ComfyUi)
    }

    #[must_use]
    pub const fn authentication(self) -> Authentication {
        match self {
            Self::OpenAi | Self::Anthropic | Self::Gemini => Authentication::ApiKeyRequired,
            Self::OpenAiCompatible | Self::Ollama | Self::ComfyUi => Authentication::ApiKeyOptional,
        }
    }
}
