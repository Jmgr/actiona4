use const_default::ConstDefault;
use macros::Parameter;
use serde::{Deserialize, Serialize};

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

/// One row in a literal array. Only an explicitly marked expression runs as code.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum ArrayItem {
    Text(String),
    Number(f64),
    Boolean(bool),
    Null,
    Expression(String),
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Array(pub Vec<ArrayItem>);

impl Array {
    /// Shared by the expression editor and execution. A trailing line comment in
    /// one expression must not swallow a closing parenthesis or another item.
    #[must_use]
    pub fn expression(&self) -> String {
        let mut source = String::from("[");
        for (index, item) in self.0.iter().enumerate() {
            if index > 0 {
                source.push_str(", ");
            }
            match item {
                ArrayItem::Text(text) => {
                    source.push_str(&serde_json::to_string(text).expect("string serializes"));
                }
                ArrayItem::Number(n) => source.push_str(&n.to_string()),
                ArrayItem::Boolean(b) => source.push_str(if *b { "true" } else { "false" }),
                ArrayItem::Null => source.push_str("null"),
                ArrayItem::Expression(code) => {
                    source.push('(');
                    source.push_str(code);
                    if code.contains("//") {
                        source.push('\n');
                    }
                    source.push(')');
                }
            }
        }
        source.push(']');
        source
    }
}

impl ParameterSummary for Array {
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.value("summary-array-items", self.0.len())
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = Array)]
pub struct ArrayParameter;
