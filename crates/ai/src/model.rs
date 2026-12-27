use std::collections::BTreeMap;

use serde::Serialize;
use strum::{IntoEnumIterator as _, IntoStaticStr};

use crate::{Capability, CapabilitySupport, Error, catalogue::CatalogueInfo};

#[derive(Clone, Copy, Debug, Eq, IntoStaticStr, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase", const_into_str)]
pub enum ModelKind {
    Model,
    Checkpoint,
}

/// The server's fields are kept separate from optional offline catalogue hints.
#[derive(Debug, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub display_name: Option<String>,
    pub kind: ModelKind,
    pub capabilities: BTreeMap<Capability, CapabilitySupport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalogue: Option<CatalogueInfo>,
}

impl ModelInfo {
    #[must_use]
    pub fn new(id: String) -> Self {
        Self {
            id,
            display_name: None,
            catalogue: None,
            kind: ModelKind::Model,
            capabilities: Capability::iter()
                .map(|c| (c, CapabilitySupport::Unknown))
                .collect(),
        }
    }

    pub(crate) fn set_supported(&mut self, capability: Capability, supported: bool) {
        let support = if supported {
            CapabilitySupport::Supported
        } else {
            CapabilitySupport::Unsupported
        };
        self.capabilities.insert(capability, support);
    }
}

#[derive(Debug)]
pub struct DiscoveryWarning {
    pub model_id: String,
    pub error: Error,
}

#[derive(Debug, Default)]
pub struct Discovery {
    pub models: Vec<ModelInfo>,
    /// Optional detail requests can fail without invalidating the catalogue.
    pub warnings: Vec<DiscoveryWarning>,
}
