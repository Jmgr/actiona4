use rig_core::providers::{
    openai::wire::{self, Dialect},
    xai,
};
use serde::{Deserialize, Serialize};
use strum::{EnumIter, EnumString, IntoStaticStr};

const COMPATIBLE: Dialect = {
    let mut dialect = Dialect::gateway("openai-compatible", "", "");
    dialect.quirks.auth = wire::Auth::OptionalBearer;
    dialect
};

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
    Groq,
    DeepSeek,
    XAi,
    Mistral,
    OpenRouter,
    #[serde(rename = "openai-compatible")]
    #[strum(serialize = "openai-compatible")]
    OpenAiCompatible,
    Ollama,
    LmStudio,
    LlamaCpp,
    ComfyUi,
}

impl Provider {
    /// Providers implemented by the text generation client.
    #[must_use]
    pub const fn supports_text_generation(self) -> bool {
        !matches!(self, Self::ComfyUi)
    }

    /// Providers with an image adapter in the generation client.
    #[must_use]
    pub const fn supports_image_generation(self) -> bool {
        matches!(self, Self::OpenAi | Self::Gemini | Self::XAi)
    }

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
            Self::Groq => "Groq",
            Self::DeepSeek => "DeepSeek",
            Self::XAi => "xAI",
            Self::Mistral => "Mistral",
            Self::OpenRouter => "OpenRouter",
            Self::OpenAiCompatible => "OpenAI-compatible",
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::LlamaCpp => "llama.cpp",
            Self::ComfyUi => "ComfyUI",
        }
    }

    /// Use Rig's endpoint and protocol conventions for OpenAI-style APIs.
    pub(crate) const fn dialect(self) -> Option<&'static Dialect> {
        match self {
            Self::OpenAi => Some(&wire::OPENAI),
            Self::OpenAiCompatible | Self::LmStudio => Some(&COMPATIBLE),
            Self::LlamaCpp => Some(&wire::LLAMACPP),
            Self::Groq => Some(&wire::GROQ),
            Self::DeepSeek => Some(&wire::DEEPSEEK),
            Self::XAi => Some(&xai::DIALECT),
            Self::Mistral => Some(&wire::MISTRAL),
            Self::OpenRouter => Some(&wire::OPENROUTER),
            Self::Gemini | Self::Anthropic | Self::Ollama | Self::ComfyUi => None,
        }
    }

    /// Base URL. Provider clients will supply their own API routes and versions.
    #[must_use]
    pub fn default_endpoint(self) -> Option<&'static str> {
        match self {
            Self::Anthropic => Some("https://api.anthropic.com/"),
            Self::Gemini => Some("https://generativelanguage.googleapis.com/"),
            Self::OpenAiCompatible => None,
            Self::Ollama => Some("http://localhost:11434/"),
            Self::LmStudio => Some("http://localhost:1234/v1"),
            Self::LlamaCpp => Some("http://127.0.0.1:9931/v1"),
            Self::ComfyUi => Some("http://localhost:8188/"),
            _ => self.dialect().map(|dialect| dialect.base_url),
        }
    }

    /// Text servers whose fixed loopback default can be queried before setup.
    #[must_use]
    pub const fn has_local_model_discovery(self) -> bool {
        matches!(self, Self::Ollama | Self::LmStudio | Self::LlamaCpp)
    }

    #[must_use]
    pub const fn configurable_endpoint(self) -> bool {
        self.has_local_model_discovery() || matches!(self, Self::OpenAiCompatible | Self::ComfyUi)
    }

    #[must_use]
    pub const fn requires_api_key(self) -> bool {
        !self.configurable_endpoint()
    }
}
