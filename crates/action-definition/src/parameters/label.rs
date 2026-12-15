use const_default::ConstDefault;
use macros::Parameter;
use serde::{Deserialize, Serialize};

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Label(String);

impl Label {
    pub fn new(label: impl Into<String>) -> Self {
        Self(label.into())
    }

    #[must_use]
    pub fn inner(&self) -> &str {
        &self.0
    }
}

impl ParameterSummary for Label {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        let name = self.inner();
        (!name.trim().is_empty()).then(|| name.to_owned())
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = Label)]
pub struct LabelParameter;
