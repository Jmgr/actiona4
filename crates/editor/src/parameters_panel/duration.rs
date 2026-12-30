use std::{collections::HashMap, sync::LazyLock, time::Duration};

use action_definition::{
    TranslationKey,
    parameters::{ParameterKind, duration::DurationValue},
};
use fluent::{FluentResource, concurrent::FluentBundle};
use gpui_kit::{
    Context, SharedString,
    component::input::{Input, InputGroup},
};
use regex::Regex;
use serde_json::{Value, json};

use super::{
    Field,
    codec::Invalid,
    editor::{LineEditor, LineInput},
};
use crate::translations::{BUNDLED_LOCALES, Translations};

pub(super) struct DurationEditor {
    pub input: LineInput,
}

// Fluent supplies the visible label and optional input aliases. The unit
// passed to Jiff is independent of the language in which the user typed it.
struct Unit {
    key: &'static str,
    symbol: &'static str,
    duration: Duration,
    presets: &'static [u32],
}

const UNITS: &[Unit] = &[
    Unit {
        key: "editor-duration-ms",
        symbol: "ms",
        duration: Duration::from_millis(1),
        presets: &[100, 250, 500],
    },
    Unit {
        key: "editor-duration-s",
        symbol: "s",
        duration: Duration::from_secs(1),
        presets: &[1, 2, 5, 10, 30],
    },
    Unit {
        key: "editor-duration-min",
        symbol: "min",
        duration: Duration::from_mins(1),
        presets: &[1, 5, 15, 30],
    },
    Unit {
        key: "editor-duration-hour",
        symbol: "h",
        duration: Duration::from_hours(1),
        presets: &[1],
    },
    Unit {
        key: "editor-duration-us",
        symbol: "us",
        duration: Duration::from_micros(1),
        presets: &[],
    },
    Unit {
        key: "editor-duration-ns",
        symbol: "ns",
        duration: Duration::from_nanos(1),
        presets: &[],
    },
];

impl Unit {
    fn spellings(&self, bundle: &FluentBundle<FluentResource>) -> Vec<String> {
        let mut words = Vec::new();
        if let Some(label) = TranslationKey::new(self.key).resolve(bundle) {
            words.push(label.into_owned());
        }
        if let Some(aliases) = TranslationKey::with_attribute(self.key, "aliases").resolve(bundle) {
            words.extend(aliases.split(',').map(|word| word.trim().to_owned()));
        }
        words
    }
}

impl DurationEditor {
    fn presets(tr: &Translations) -> Vec<(SharedString, Value)> {
        let mut items = Vec::new();
        for unit in UNITS {
            let label = tr.text(unit.key);
            for &count in unit.presets {
                let value = DurationValue::new(unit.duration * count);
                items.push((format!("{count} {label}").into(), json!(value)));
            }
        }
        items
    }

    fn localized(input: &str) -> String {
        // Accept pasted values from any bundled locale, even after switching languages.
        static ALIASES: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
            let mut aliases = HashMap::new();
            for locale in BUNDLED_LOCALES {
                let Ok(bundle) = locale.bundle() else {
                    continue;
                };
                for unit in UNITS {
                    for word in unit.spellings(&bundle) {
                        aliases.insert(word.to_lowercase(), unit.symbol);
                    }
                }
            }
            aliases
        });
        static TOKEN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"[\p{L}\p{M}]+|\s+").expect("valid duration tokens"));
        TOKEN
            .replace_all(input, |captures: &regex::Captures<'_>| {
                let token = &captures[0];
                if token.trim().is_empty() {
                    return " ".to_owned();
                }
                ALIASES
                    .get(&token.to_lowercase())
                    .copied()
                    .unwrap_or(token)
                    .to_owned()
            })
            .into_owned()
    }
}

impl LineEditor for DurationEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    const HINT: Option<&'static str> = Some("editor-param-duration-hint");

    fn display(value: &Value) -> String {
        serde_json::from_value::<DurationValue>(value.clone())
            .map_or_else(|_| value.to_string(), DurationValue::display_text)
    }

    fn parse(_: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        let input = input.trim();
        if let Ok(ms) = input.parse::<u64>() {
            return Ok(json!(DurationValue::new(Duration::from_millis(ms))));
        }
        input
            .parse::<DurationValue>()
            .or_else(|_| Self::localized(input).parse())
            .map(|value| json!(value))
            .map_err(|_| Invalid::Format("editor-param-duration"))
    }

    fn render_input(
        &self,
        group: InputGroup,
        input: Input,
        field: &Field,
        cx: &Context<Field>,
    ) -> InputGroup {
        let group = group.input(input);
        if field.data.disabled {
            return group;
        }
        let menu = Field::suggestions("durations", "editor-param-durations", cx, Self::presets);
        group.addon(menu)
    }
}

#[cfg(test)]
mod tests {
    use action_definition::parameters::ParameterStorage;

    use super::*;

    #[test]
    fn every_translated_preset_can_also_be_typed() {
        for locale in BUNDLED_LOCALES {
            let tr = Translations::load(Some(&locale.id.to_string())).unwrap();
            for (label, value) in DurationEditor::presets(&tr) {
                assert_eq!(
                    DurationEditor::parse(&DurationValue::KIND, &label).unwrap(),
                    value,
                    "{label}"
                );
            }
        }
    }

    #[test]
    fn every_unit_spelling_has_the_same_meaning_across_locales() {
        for locale in BUNDLED_LOCALES {
            let bundle = locale.bundle().unwrap();
            for unit in UNITS {
                let spellings = unit.spellings(&bundle);
                assert!(
                    !spellings.is_empty(),
                    "{} is missing {}",
                    locale.id,
                    unit.key
                );
                for word in spellings {
                    let text = format!("2 {word}");
                    let expected = json!(DurationValue::new(unit.duration * 2));
                    assert_eq!(
                        DurationEditor::parse(&DurationValue::KIND, &text).unwrap(),
                        expected,
                        "{}: {text}",
                        locale.id
                    );
                }
            }
        }
    }

    #[test]
    fn localized_input_uses_the_same_storage_as_canonical_input() {
        let parse = |text| DurationEditor::parse(&DurationValue::KIND, text).unwrap();
        assert_eq!(parse("1 heure 30 minutes"), parse("1h30m"));
        assert_eq!(parse("1,5\u{202f}seconde"), parse("1.5s"));
        assert_eq!(parse("250 millisecondes"), parse("250"));
        assert_eq!(parse("2HEURES3min 4Secondes"), parse("2h3m4s"));
        assert_eq!(parse("2 microsecondes 5 nanosecondes"), parse("2005ns"));
        assert_eq!(parse("5min 30secondes"), parse("330s"));
        assert!(DurationEditor::parse(&DurationValue::KIND, "1 heurex").is_err());
    }
}
