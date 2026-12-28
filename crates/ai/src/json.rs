use jsonschema::{Validator, draft202012};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::{ConnectionTarget, Error, Generation, Result, TextGenerationRequest, generate_text};

/// A self-contained Draft 2020-12 schema, optionally sent through Rig's native format.
#[derive(Default)]
pub struct JsonOptions {
    pub schema: Option<String>,
    pub native_schema: bool,
}

const JSON_INSTRUCTIONS: &str = "Return exactly one valid JSON value. Use double quotes for strings and object keys. Do not include Markdown, comments or explanations.";

impl JsonOptions {
    fn prepare(self, request: &mut TextGenerationRequest) -> Result<Option<Validator>> {
        request.append_instructions(JSON_INSTRUCTIONS);
        let Some(source) = self.schema.filter(|s| !s.trim().is_empty()) else {
            if self.native_schema {
                return Err(Error::NativeSchemaRequired);
            }
            return Ok(None);
        };
        let schema: Value =
            serde_json::from_str(&source).map_err(|error| Error::InvalidSchemaSyntax {
                line: error.line(),
                column: error.column(),
            })?;
        // Compile the original schema before Rig can adapt it for a provider.
        // jsonschema's HTTP and file resolvers are disabled in the workspace.
        let validator = draft202012::options()
            .offline()
            .build(&schema)
            .map_err(|_| Error::InvalidSchema)?;
        if self.native_schema {
            if !schema.is_object() {
                return Err(Error::NativeSchemaRequired);
            }
            request.output_schema = Some(schema.try_into().map_err(|_| Error::InvalidSchema)?);
        } else {
            request.append_instructions(&format!(
                "The value must satisfy this JSON Schema:\n{schema}"
            ));
        }
        Ok(Some(validator))
    }
}

fn parse_json(text: &str, validator: Option<&Validator>) -> Result<Value> {
    let value = serde_json::from_str(text).map_err(|error| Error::InvalidGeneratedJson {
        line: error.line(),
        column: error.column(),
    })?;
    if let Some(validator) = validator {
        // The instance path and the error message can both contain generated data.
        validator
            .validate(&value)
            .map_err(|error| Error::SchemaMismatch(error.schema_path().to_string()))?;
    }
    Ok(value)
}

/// Generate one complete JSON value and check it before publishing any output.
pub async fn generate_json(
    target: &ConnectionTarget,
    mut request: TextGenerationRequest,
    options: JsonOptions,
    token: &CancellationToken,
) -> Result<Generation<Value>> {
    let validator = options.prepare(&mut request)?;
    let Generation { value, metadata } = generate_text(target, request, token).await?;
    Ok(Generation {
        value: parse_json(&value, validator.as_ref())?,
        metadata,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn options(schema: &Value, native_schema: bool) -> JsonOptions {
        JsonOptions {
            schema: Some(schema.to_string()),
            native_schema,
        }
    }

    #[test]
    fn accepts_one_complete_value_of_any_json_type() {
        for value in [
            json!({"prices":[3.5,null,"été 🌻"]}),
            json!({}),
            json!([]),
            json!("hello"),
            json!(-2.5),
            json!(false),
            Value::Null,
        ] {
            assert_eq!(parse_json(&format!(" \n{value}\t"), None).unwrap(), value);
        }
        for input in [
            "",
            "NaN",
            "[1,]",
            "null false",
            "true extra",
            "{",
            "Here is 42",
            "```json\n{}\n```",
        ] {
            assert!(matches!(
                parse_json(input, None),
                Err(Error::InvalidGeneratedJson { .. })
            ));
        }
    }

    #[test]
    fn both_modes_enforce_original_constraints_and_internal_references() {
        let schema = json!({
            "type":"object", "required":["prices"],
            "properties":{"prices":{"type":"array","items":{"$ref":"#/$defs/price"}}},
            "$defs":{"price":{"type":"number","minimum":0}}
        });
        for native in [true, false] {
            let mut request = TextGenerationRequest::new("model", "prompt");
            request.system_instructions = Some("custom".into());
            let validator = options(&schema, native).prepare(&mut request).unwrap();
            let instructions = request.system_instructions.unwrap();
            assert!(instructions.starts_with("custom\n\nReturn exactly one valid JSON value"));
            assert_eq!(instructions.contains("prices"), !native);
            assert_eq!(request.output_schema.is_some(), native);
            let validator = validator.as_ref();
            assert!(parse_json(r#"{"prices":[0,3.5]}"#, validator).is_ok());
            for invalid in [r#"{"prices":[-1]}"#, "{}", r#"{"prices":["private"]}"#] {
                let error = parse_json(invalid, validator).unwrap_err();
                assert!(matches!(error, Error::SchemaMismatch(_)));
                assert!(!error.to_string().contains("private"));
            }
        }
    }

    #[test]
    fn invalid_or_external_schemas_fail_before_generation() {
        let mut request = TextGenerationRequest::new("model", "prompt");
        for schema in [
            json!({"type":"invalid"}),
            json!({"$ref":"file:///unavailable"}),
            json!({"$ref":"https://example.invalid/schema"}),
            json!({"$ref":"#/$defs/missing"}),
            json!([]),
            Value::Null,
        ] {
            assert!(matches!(
                options(&schema, false).prepare(&mut request),
                Err(Error::InvalidSchema)
            ));
        }
        let missing = JsonOptions {
            schema: None,
            native_schema: true,
        };
        assert!(matches!(
            missing.prepare(&mut request),
            Err(Error::NativeSchemaRequired)
        ));
        for boolean in [true, false] {
            let validator = options(&json!(boolean), false)
                .prepare(&mut request)
                .unwrap();
            assert_eq!(parse_json("null", validator.as_ref()).is_ok(), boolean);
            assert!(matches!(
                options(&json!(boolean), true).prepare(&mut request),
                Err(Error::NativeSchemaRequired)
            ));
        }
    }
}
