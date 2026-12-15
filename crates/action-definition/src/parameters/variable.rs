use const_default::ConstDefault;
use macros::Parameter;
use serde::{Deserialize, Serialize};

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Variable(String);

impl Variable {
    pub fn new(variable: impl Into<String>) -> Self {
        Self(variable.into())
    }

    #[must_use]
    pub fn inner(&self) -> &str {
        &self.0
    }
}

impl ParameterSummary for Variable {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        let name = self.inner();
        (!name.trim().is_empty()).then(|| name.to_owned())
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = Variable)]
pub struct VariableParameter;
