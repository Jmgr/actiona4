use action_definition::parameters::{Parameter, validation::ValidationError};
use fluent::FluentArgs;
use gpui_kit::SharedString;
use serde_json::{Value, json};

use crate::translations::Translations;

#[derive(Debug)]
pub(super) enum Invalid {
    Format(&'static str),
    Constraint(ValidationError),
    Schema(String),
    Script(String),
}

impl From<ValidationError> for Invalid {
    fn from(error: ValidationError) -> Self {
        Self::Constraint(error)
    }
}

impl Invalid {
    pub fn message(&self, tr: &Translations) -> SharedString {
        use ValidationError::*;
        let mut args = FluentArgs::new();
        let key = match self {
            Self::Format(key) => return tr.text(key),
            Self::Script(message) => return message.clone().into(),
            Self::Schema(detail) => {
                args.set("detail", detail.as_str());
                "editor-param-schema-invalid"
            }
            Self::Constraint(error) => {
                let (key, limit) = match error {
                    IntegerBelowMin { min } => ("editor-param-min", min.to_string()),
                    IntegerAboveMax { max } => ("editor-param-max", max.to_string()),
                    DecimalBelowMin { min } => ("editor-param-min", min.to_string()),
                    DecimalAboveMax { max } => ("editor-param-max", max.to_string()),
                    UnsignedIntegerBelowMin { min } => ("editor-param-min", min.to_string()),
                    UnsignedIntegerAboveMax { max } => ("editor-param-max", max.to_string()),
                    DecimalNotFinite => return tr.text("editor-param-decimal"),
                    TextTooLong { max_length } => ("editor-param-length", max_length.to_string()),
                };
                args.set("limit", limit);
                key
            }
        };
        tr.resolve_with_args(action_definition::TranslationKey::new(key), Some(&args))
            .map_or_else(|| tr.text(key), SharedString::from)
    }
}

pub(super) fn literal(parameter: &Parameter, value: &Value) -> Option<Value> {
    if !parameter.scriptable {
        return Some(value.clone());
    }
    value.get("value").cloned()
}

pub(super) fn is_unset(parameter: &Parameter, value: &Value) -> bool {
    parameter.optional
        && (value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()))
}

pub(super) fn expression(parameter: &Parameter, source: &str) -> Value {
    if !parameter.scriptable {
        return source.into();
    }
    if parameter.optional && source.trim().is_empty() {
        return encode(parameter, Value::Null);
    }
    json!({"mode":"script","source":source})
}

pub(super) fn encode(parameter: &Parameter, value: Value) -> Value {
    let value = if is_unset(parameter, &value) {
        Value::Null
    } else {
        value
    };
    if parameter.scriptable {
        json!({"mode":"static","value":value})
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use action_definition::{
        actions::{ACTION_DEFINITIONS, MessageBox},
        parameters::ParameterKind,
    };

    use super::*;

    #[test]
    fn round_trip_declared_defaults_including_unset_and_enum_values() {
        for def in ACTION_DEFINITIONS {
            let defaults = serde_json::to_value((def.create_instance)()).unwrap();
            for p in def.parameters {
                let v = &defaults[p.id];
                let Some(literal) = literal(p, v) else {
                    assert!(p.scriptable);
                    continue;
                };
                if literal.is_null() {
                    assert!(p.optional);
                } else if let ParameterKind::Enum(settings) = &p.kind {
                    assert!(
                        settings
                            .variants
                            .iter()
                            .any(|variant| variant.id == literal)
                    );
                }
                assert_eq!(encode(p, literal), *v);
            }
        }
    }

    #[test]
    fn only_optional_fields_treat_blank_input_as_unset() {
        let title = MessageBox::DEFINITION
            .parameters
            .iter()
            .find(|p| p.id == "title")
            .unwrap();
        let text = MessageBox::DEFINITION
            .parameters
            .iter()
            .find(|p| p.id == "text")
            .unwrap();
        assert_eq!(encode(text, json!(""))["value"], "");
        assert_eq!(encode(title, Value::Null), encode(title, json!("")));
        assert_eq!(encode(title, Value::Null), encode(title, json!(" \n ")));
        assert_eq!(expression(title, " "), encode(title, Value::Null));
        assert_eq!(expression(title, "vars.title")["source"], "vars.title");
        assert_eq!(encode(title, json!(" Hello "))["value"], " Hello ");
    }
}
