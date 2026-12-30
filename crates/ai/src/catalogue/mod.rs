//! Public suggestions and offline annotations. Never use these hints to
//! infer account access or change a generation request.

use std::collections::BTreeMap;

use rig_core::{
    catalog::{Catalog, Matched, ModelSpec, Pricing},
    providers::registry::ProviderId,
};
use serde::Serialize;

use crate::{Capability, CapabilitySupport, ModelInfo, ModelKind, Provider};

mod cloud;

pub use cloud::CloudCatalogue;

/// Compact metadata for the CLI's discovery JSON. The picker reads Rig's
/// `ModelSpec` directly.
#[derive(Debug, Serialize)]
pub struct CatalogueInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub context_window: Option<u32>,
    pub max_output_tokens: Option<u32>,
    pub pricing: Option<Pricing>,
    pub reasoning: bool,
    pub deprecated: bool,
    pub snapshot: bool,
    /// Only hints for capabilities the server did not specify.
    pub capabilities: BTreeMap<Capability, CapabilitySupport>,
}

fn vendor(provider: Provider) -> Option<ProviderId> {
    ProviderId::catalog(match provider {
        Provider::Gemini => "gcp.gemini",
        // Third-party and local servers can reuse any upstream model ID.
        _ if provider.configurable_endpoint() => return None,
        _ => provider.id(),
    })
}

impl ModelInfo {
    fn lookup(&self, catalogue: &Catalog, provider: Provider) -> Option<CatalogueInfo> {
        if self.kind != ModelKind::Model {
            return None;
        }
        let row = catalogue.get(vendor(provider)?, &self.id)?;
        let spec = row.spec;
        let mut capabilities = hints(spec);
        capabilities.retain(|cap, _| self.capabilities.get(cap).is_none_or(|s| s.is_unknown()));
        Some(CatalogueInfo {
            id: spec.id.clone(),
            name: spec.display_name.clone(),
            description: spec.details.description.clone(),
            context_window: spec.context_window,
            max_output_tokens: spec.max_output_tokens,
            pricing: token_pricing(spec),
            reasoning: spec.reasoning.supported(),
            deprecated: spec.deprecated,
            snapshot: matches!(row.matched, Matched::SnapshotOf(_)) || is_dated_model(&self.id),
            capabilities,
        })
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.display_name
            .as_deref()
            .or_else(|| self.catalogue.as_ref().map(|c| c.name.as_str()))
    }

    #[must_use]
    pub fn support(&self, capability: Capability) -> CapabilitySupport {
        self.capabilities
            .get(&capability)
            .filter(|s| !s.is_unknown())
            .or_else(|| self.catalogue.as_ref()?.capabilities.get(&capability))
            .copied()
            .unwrap_or(CapabilitySupport::Unknown)
    }
}

// Rig's exact matches also include some dated releases in their own right.
#[must_use]
pub fn is_dated_model(id: &str) -> bool {
    let Some((_, suffix)) = id.rsplit_once("-20") else {
        return false;
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    (suffix.len() == 6 && digits(suffix))
        || (suffix.len() == 8
            && suffix.as_bytes()[2] == b'-'
            && suffix.as_bytes()[5] == b'-'
            && suffix.split('-').all(digits))
}

/// A pair of zero rates can mean the provider charges per request.
/// Keep a zero rate on one side if the other side has a price.
#[must_use]
pub fn token_pricing(spec: &ModelSpec) -> Option<Pricing> {
    spec.pricing
        .filter(|price| price.input > 0.0 || price.output > 0.0)
}

/// The image picker needs a dedicated generator. Mixed text and image
/// output can also describe research agents.
#[must_use]
pub fn is_image_suggestion(spec: &ModelSpec) -> bool {
    !spec.deprecated
        && (spec.details.kind.as_deref() == Some("image")
            || (spec.details.kind.is_none()
                && spec.input.text
                && spec.details.output.is_some_and(|o| o.image && !o.text)))
}

/// A text output on a specialized endpoint (e.g. embeddings) does not
/// imply that the model accepts completion requests.
#[must_use]
pub fn text_generation_support(spec: &ModelSpec) -> CapabilitySupport {
    use CapabilitySupport::{Supported, Unknown, Unsupported};

    match spec.details.kind.as_deref() {
        Some(
            "embedding" | "image" | "music" | "speech" | "transcription" | "video" | "realtime",
        ) => Unsupported,
        _ if !spec.input.text || spec.details.output.is_some_and(|o| !o.text) => Unsupported,
        // Music generators can return accompanying text. Mixed output alone
        // does not establish that the model can answer a text-only request.
        None if spec.details.output.is_some_and(|o| !o.audio) => Supported,
        _ => Unknown,
    }
}

fn hints(spec: &ModelSpec) -> BTreeMap<Capability, CapabilitySupport> {
    use Capability::*;
    use CapabilitySupport::Supported;

    let mut hints = BTreeMap::new();
    let text = text_generation_support(spec);
    if !text.is_unknown() {
        hints.insert(TextGeneration, text);
    }
    if text.is_supported() && spec.input.image {
        hints.insert(ImageUnderstanding, Supported);
    }
    let specialized = match spec.details.kind.as_deref() {
        Some("embedding") => Embeddings,
        Some("image") => ImageGeneration,
        Some("speech") => SpeechSynthesis,
        Some("transcription") => SpeechRecognition,
        None if text.is_supported() && spec.details.output.is_some_and(|o| o.image) => {
            ImageGeneration
        }
        _ => return hints,
    };
    hints.insert(specialized, Supported);
    hints
}
