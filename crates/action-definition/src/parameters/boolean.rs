use const_default::ConstDefault;
use macros::Parameter;

use super::ParameterSummary;
use crate::{TranslationKey, actions::SummaryFormatter};

impl ParameterSummary for bool {
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.resolve(TranslationKey::new(if *self {
            "summary-true"
        } else {
            "summary-false"
        }))
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = bool)]
pub struct BooleanParameter;
