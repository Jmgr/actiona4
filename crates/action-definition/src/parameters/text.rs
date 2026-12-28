use const_default::ConstDefault;
use macros::Parameter;

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

impl ParameterSummary for String {
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.quoted_text(self)
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = String)]
pub struct TextParameter {
    pub max_length: Option<u64>,
    pub picker: Option<PathPicker>,
}

#[derive(Clone, Copy, Debug)]
pub enum PathPicker {
    File,
    FileOrFolder,
}
