use const_default::ConstDefault;
use macros::Parameter;

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

impl ParameterSummary for i64 {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        Some(self.to_string())
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = i64)]
pub struct IntegerParameter {
    pub min: Option<i64>,
    pub max: Option<i64>,
}
