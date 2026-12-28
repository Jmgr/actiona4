use action_definition::parameters::ParameterKind;
use ai::{ConnectionTarget, Provider};
use gpui_kit::{
    Context,
    component::input::{Input, InputGroup},
};
use serde_json::Value;

use super::{
    Field,
    codec::Invalid,
    editor::{LineEditor, LineInput},
};

pub(super) struct ImageOptionEditor {
    input: LineInput,
    choices: &'static [&'static str],
    title: &'static str,
}

fn suggestions(provider: Option<Provider>, parameter: &str) -> &'static [&'static str] {
    match (parameter, provider) {
        ("quality", Some(Provider::Gemini)) => &[],
        ("quality", Some(Provider::XAi)) => &["auto", "low", "medium"],
        ("quality", _) => &["auto", "low", "medium", "high", "xhigh", "max"],
        ("size", Some(Provider::OpenAi)) => &[
            "auto",
            "1024x1024",
            "1536x1024",
            "1024x1536",
            "2048x2048",
            "2048x1152",
            "3840x2160",
            "2160x3840",
        ],
        ("size", Some(Provider::Gemini)) => &["512", "1K", "2K", "4K"],
        ("size", Some(Provider::XAi)) => &["1K", "2K"],
        ("size", None) => &[
            "auto",
            "1024x1024",
            "1536x1024",
            "1024x1536",
            "512",
            "1K",
            "2K",
            "4K",
        ],
        _ => &[],
    }
}

impl ImageOptionEditor {
    pub fn new(input: LineInput, target: &ConnectionTarget, parameter: &str) -> Self {
        let provider = match target {
            ConnectionTarget::Provider(account) => Some(account.provider),
            ConnectionTarget::Automatic { .. } => None,
        };
        Self {
            input,
            choices: suggestions(provider, parameter),
            title: if parameter == "size" {
                "editor-ai-size-suggestions"
            } else {
                "editor-ai-quality-suggestions"
            },
        }
    }
}

impl LineEditor for ImageOptionEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    fn parse(_: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        let text = input.trim();
        Ok(if text.is_empty() {
            Value::Null
        } else {
            text.into()
        })
    }

    fn render_input(
        &self,
        group: InputGroup,
        input: Input,
        field: &Field,
        cx: &Context<Field>,
    ) -> InputGroup {
        let group = group.input(input);
        if field.data.disabled || self.choices.is_empty() {
            return group;
        }
        let choices = self.choices;
        group.addon(Field::suggestions(
            "image-options",
            self.title,
            cx,
            move |_| choices.iter().map(|&s| (s.into(), s.into())).collect(),
        ))
    }
}
