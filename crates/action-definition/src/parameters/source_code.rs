use const_default::ConstDefault;
use macros::Parameter;
use serde::{Deserialize, Serialize};

use super::ParameterSummary;
use crate::actions::{SummaryFormatter, summary::truncate_to_first_line};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct SourceCode(String);

impl SourceCode {
    pub fn new(source: impl Into<String>) -> Self {
        Self(source.into())
    }

    #[must_use]
    pub fn inner(&self) -> &str {
        &self.0
    }
}

impl From<String> for SourceCode {
    fn from(source: String) -> Self {
        Self::new(source)
    }
}

impl From<&str> for SourceCode {
    fn from(source: &str) -> Self {
        Self::new(source)
    }
}

impl ParameterSummary for SourceCode {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        let source = self.inner().trim();
        (!source.is_empty()).then(|| truncate_to_first_line(source))
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = SourceCode)]
pub struct SourceCodeParameter;
