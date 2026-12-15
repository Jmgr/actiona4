use const_default::ConstDefault;
use macros::Parameter;

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

impl ParameterSummary for f64 {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        Some(self.to_string())
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = f64)]
pub struct DecimalParameter {
    pub min: Option<f64>,
    pub max: Option<f64>,
}
