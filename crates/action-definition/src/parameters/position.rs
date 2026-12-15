use const_default::ConstDefault;
use macros::Parameter;
use types::Point;

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

impl ParameterSummary for Point {
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.format(
            "summary-coordinates",
            [
                ("x", self.x.to_string().into()),
                ("y", self.y.to_string().into()),
            ],
        )
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = Point)]
pub struct PositionParameter;
