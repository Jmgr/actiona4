use ai::{ConnectionScope, ConnectionSelection, ConnectionTarget};
use const_default::ConstDefault;
use macros::Parameter;

use super::ParameterSummary;
use crate::{TranslationKey, actions::SummaryFormatter};

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = ConnectionTarget)]
pub struct AiConnectionParameter;

impl ParameterSummary for ConnectionTarget {
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        match self {
            Self::Automatic { connection } => {
                format.resolve(TranslationKey::new(match connection {
                    ConnectionScope::Any => "ai-any-connection",
                    ConnectionScope::Cloud => "ai-cloud-connection",
                    ConnectionScope::Local => "ai-local-connection",
                }))
            }
            Self::Provider(reference) => {
                let provider = reference.provider.display_name();
                match &reference.selection {
                    ConnectionSelection::Any => format.value("ai-provider-connection", provider),
                    ConnectionSelection::Named(name) => Some(format!("{provider} · {name}")),
                }
            }
        }
    }
}
