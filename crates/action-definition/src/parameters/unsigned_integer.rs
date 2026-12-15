use const_default::ConstDefault;
use macros::Parameter;

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

impl ParameterSummary for u32 {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        Some(self.to_string())
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = u32)]
pub struct UnsignedIntegerParameter {
    pub min: Option<u32>,
    pub max: Option<u32>,
}
