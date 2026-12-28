use std::{borrow::Cow, cmp::Ordering, rc::Rc};

use action_definition::{
    TranslationKey,
    actions::{ActionDefinition, SummaryFormatter},
    parameters::Parameter,
};
use color_eyre::{Result, eyre::eyre};
use fluent::{FluentArgs, FluentBundle, FluentResource};
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use gpui_kit::{Global, SharedString};
use icu_collator::{CollatorBorrowed, options::CollatorOptions};
use unic_langid::{LanguageIdentifier, langid};

#[derive(Eq, PartialEq)]
pub struct Locale {
    pub id: LanguageIdentifier,
    pub name: &'static str,
    actions: &'static str,
    editor: &'static str,
}

impl AsRef<LanguageIdentifier> for Locale {
    fn as_ref(&self) -> &LanguageIdentifier {
        &self.id
    }
}

impl Locale {
    pub(crate) fn bundle(&self) -> Result<FluentBundle<FluentResource>> {
        let mut bundle = FluentBundle::new(vec![self.id.clone()]);
        for (name, source) in [
            ("action definitions", self.actions),
            ("editor", self.editor),
        ] {
            let resource = FluentResource::try_new(source.to_owned()).map_err(|(_, errors)| {
                eyre!("invalid {name} translations for {}: {errors:?}", self.id)
            })?;
            bundle.add_resource(resource).map_err(|errors| {
                eyre!("cannot add {name} translations for {}: {errors:?}", self.id)
            })?;
        }
        Ok(bundle)
    }
}

macro_rules! bundled_locale {
    ($tag:literal, $name:literal) => {
        Locale {
            id: langid!($tag),
            name: $name,
            actions: include_str!(concat!("../../action-definition/locales/", $tag, ".ftl")),
            editor: include_str!(concat!("../locales/", $tag, ".ftl")),
        }
    };
}

// The first entry is the fallback locale.
pub static BUNDLED_LOCALES: &[Locale] = &[
    bundled_locale!("en-US", "English (United States)"),
    bundled_locale!("fr-FR", "Français (France)"),
];

fn find_locale<'a>(locales: &'a [Locale], tag: &str) -> Option<&'a Locale> {
    let id: LanguageIdentifier = tag.parse().ok()?;
    locales.iter().find(|locale| locale.id == id)
}

pub fn bundled_locale(tag: &str) -> Option<&'static Locale> {
    find_locale(BUNDLED_LOCALES, tag)
}

fn select_locale<'a>(
    locales: &'a [Locale],
    preferred: Option<&str>,
    system_languages: impl IntoIterator<Item = impl AsRef<str>>,
) -> &'a Locale {
    if let Some(locale) = preferred.and_then(|tag| find_locale(locales, tag)) {
        return locale;
    }

    let requested: Vec<LanguageIdentifier> = system_languages
        .into_iter()
        .filter_map(|tag| tag.as_ref().parse().ok())
        .collect();
    negotiate_languages(&requested, locales, None, NegotiationStrategy::Lookup)
        .into_iter()
        .next()
        .unwrap_or(&locales[0])
}

#[derive(Clone)]
pub struct Translations {
    collator: Rc<CollatorBorrowed<'static>>,
    localized: Option<Rc<FluentBundle<FluentResource>>>,
    fallback: Rc<FluentBundle<FluentResource>>,
}

impl Global for Translations {}

impl Translations {
    pub fn load(preferred: Option<&str>) -> Result<Self> {
        Self::from_locale(
            select_locale(BUNDLED_LOCALES, preferred, sys_locale::get_locales()),
            &BUNDLED_LOCALES[0],
        )
    }

    fn from_locale(locale: &Locale, fallback: &Locale) -> Result<Self> {
        let id = locale.id.to_string().parse::<icu_locale_core::Locale>()?;
        let collator = CollatorBorrowed::try_new(id.into(), CollatorOptions::default())?;
        let localized = if locale.id == fallback.id {
            None
        } else {
            Some(Rc::new(locale.bundle()?))
        };
        Ok(Self {
            collator: Rc::new(collator),
            localized,
            fallback: Rc::new(fallback.bundle()?),
        })
    }

    pub fn compare_labels(&self, left: &str, right: &str) -> Ordering {
        self.collator.compare(left, right)
    }

    pub fn resolve(&self, key: TranslationKey) -> Option<Cow<'_, str>> {
        self.resolve_with_args(key, None)
    }

    pub fn resolve_with_args(
        &self,
        key: TranslationKey,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<Cow<'_, str>> {
        self.localized
            .as_ref()
            .and_then(|bundle| key.resolve_with_args(bundle, args))
            .or_else(|| key.resolve_with_args(&self.fallback, args))
    }

    pub fn parameter_placeholder(&self, parameter: &Parameter) -> Option<SharedString> {
        let resolve = |key, args: Option<&FluentArgs<'_>>| {
            self.resolve_with_args(key, args).map(Cow::into_owned)
        };
        parameter
            .placeholder(&SummaryFormatter::new(&resolve))
            .map(SharedString::from)
    }

    pub fn input_name(&self, index: usize, definition: &ActionDefinition) -> SharedString {
        let name = self
            .resolve(definition.name)
            .unwrap_or(Cow::Borrowed(definition.id));
        let args = FluentArgs::from_iter([
            ("index", fluent::FluentValue::from(index + 1)),
            ("name", name.into()),
        ]);
        self.resolve_with_args(TranslationKey::new("editor-input-name"), Some(&args))
            .unwrap_or_default()
            .into_owned()
            .into()
    }

    pub fn timeout_text(&self, value: String) -> String {
        let args = FluentArgs::from_iter([("value", value)]);
        self.resolve_with_args(TranslationKey::new("editor-input-timeout"), Some(&args))
            .unwrap_or_default()
            .into_owned()
    }

    pub fn input_count(&self, count: usize) -> SharedString {
        let args = FluentArgs::from_iter([("value", count)]);
        self.resolve_with_args(TranslationKey::new("summary-input-count"), Some(&args))
            .unwrap_or_default()
            .into_owned()
            .into()
    }

    pub fn text(&self, message: &'static str) -> SharedString {
        self.resolve(TranslationKey::new(message))
            .map_or_else(|| message.into(), SharedString::from)
    }
}

#[cfg(test)]
mod tests {
    use action_definition::TranslationKey;
    use fluent::FluentArgs;
    use unic_langid::langid;

    use super::{BUNDLED_LOCALES, Locale, Translations, select_locale};

    static FRENCH: Locale = Locale {
        id: langid!("fr"),
        name: "Français",
        actions: "action-code =\n    .name = Exécuter le code",
        editor: "editor-menu-file =\n    .label = Fichier",
    };

    #[test]
    fn selects_explicit_and_system_languages_with_english_as_default() {
        let locales = [
            Locale {
                id: langid!("en-US"),
                name: "English (United States)",
                actions: "",
                editor: "",
            },
            Locale {
                id: FRENCH.id.clone(),
                ..FRENCH
            },
        ];

        assert_eq!(
            select_locale(&locales, Some("EN-us"), ["fr-CA"]).id,
            langid!("en-US")
        );
        assert_eq!(select_locale(&locales, None, ["fr-CA"]).id, langid!("fr"));
        assert_eq!(
            select_locale(&locales, Some("de-DE"), ["bad locale", "fr-CA"]).id,
            langid!("fr")
        );
        assert_eq!(
            select_locale(&locales, Some("bad locale"), ["ja-JP"]).id,
            langid!("en-US")
        );
    }

    #[test]
    fn falls_back_to_english_for_missing_messages_and_attributes() {
        let translations = Translations::from_locale(&FRENCH, &BUNDLED_LOCALES[0])
            .expect("load French fixture and bundled English");
        let action = TranslationKey::with_attribute("action-code", "name");
        assert_eq!(
            translations.resolve(action).as_deref(),
            Some("Exécuter le code")
        );
        assert_eq!(
            translations.text("editor-settings-title").as_str(),
            "Settings"
        );
        let label = TranslationKey::with_attribute("editor-menu-file", "label");
        let access_key = TranslationKey::with_attribute("editor-menu-file", "accesskey");
        assert_eq!(translations.resolve(label).as_deref(), Some("Fichier"));
        assert_eq!(translations.resolve(access_key).as_deref(), Some("F"));
    }

    #[test]
    fn falls_back_when_a_summary_fragment_has_a_formatting_error() {
        let partial_french = Locale {
            id: FRENCH.id.clone(),
            actions: "summary-offset = Décalage { $wrong }",
            ..FRENCH
        };
        let translations = Translations::from_locale(&partial_french, &BUNDLED_LOCALES[0])
            .expect("load partial French and bundled English");
        let args = FluentArgs::from_iter([("value", "(10, 20)")]);
        let key = TranslationKey::new("summary-offset");
        let text = translations
            .resolve_with_args(key, Some(&args))
            .expect("English fallback");
        assert_eq!(
            text.replace(['\u{2068}', '\u{2069}'], ""),
            "Offset (10, 20)"
        );
        assert_eq!(translations.resolve(key), None);
    }

    #[test]
    fn optional_parameters_have_localized_placeholders_without_fallback() {
        use action_definition::actions::{ACTION_DEFINITIONS, CommonParameters, SummaryFormatter};

        for locale in BUNDLED_LOCALES {
            let bundle = locale.bundle().unwrap();
            let parameters = ACTION_DEFINITIONS
                .iter()
                .flat_map(|action| action.parameters)
                .chain([
                    &CommonParameters::PAUSE_BEFORE_PARAMETER,
                    &CommonParameters::PAUSE_AFTER_PARAMETER,
                    &CommonParameters::TIMEOUT_PARAMETER,
                    &CommonParameters::GROUP_TIMEOUT_PARAMETER,
                    &CommonParameters::INPUT_TIMEOUT_PARAMETER,
                ]);
            for parameter in parameters.filter(|p| p.optional) {
                let resolve = |key: TranslationKey, args: Option<&FluentArgs<'_>>| {
                    key.resolve_with_args(&bundle, args)
                        .map(std::borrow::Cow::into_owned)
                };
                assert!(
                    parameter
                        .placeholder(&SummaryFormatter::new(&resolve))
                        .is_some_and(|text| !text.trim().is_empty()),
                    "missing placeholder for {} in {}",
                    parameter.name.id,
                    locale.id
                );
            }
        }
    }

    #[test]
    fn concrete_defaults_show_the_localized_value_first() {
        use action_definition::actions::{Click, DoubleClick, MessageBox, MoveCursor};

        let english = Translations::load(Some("en-US")).unwrap();
        let french = Translations::load(Some("fr-FR")).unwrap();
        for (action, id, en, fr) in [
            (Click::DEFINITION, "amount", "1", "1"),
            (Click::DEFINITION, "interval", "0 ms", "0 ms"),
            (Click::DEFINITION, "duration", "0 ms", "0 ms"),
            (DoubleClick::DEFINITION, "delay", "250 ms", "250 ms"),
            (MoveCursor::DEFINITION, "speed", "2000", "2000"),
            (MoveCursor::DEFINITION, "perlin_scale", "50", "50"),
            (MoveCursor::DEFINITION, "perlin_amplitude", "5", "5"),
            (MoveCursor::DEFINITION, "target_randomness", "0", "0"),
            (MoveCursor::DEFINITION, "interval", "10 ms", "10 ms"),
            (
                MoveCursor::DEFINITION,
                "tween",
                "Sine out",
                "Sinusoïdale à l’arrivée",
            ),
            (MessageBox::DEFINITION, "icon", "Info", "Information"),
        ] {
            let parameter = action.parameters.iter().find(|p| p.id == id).unwrap();
            assert!(parameter.optional);
            for (tr, value, suffix) in [(&english, en, "default"), (&french, fr, "par défaut")] {
                assert_eq!(
                    tr.parameter_placeholder(parameter)
                        .unwrap()
                        .replace(['\u{2068}', '\u{2069}'], ""),
                    format!("{value} ({suffix})"),
                    "{}.{id}",
                    action.id
                );
            }
        }
    }

    #[test]
    fn bundled_locales_load_editor_and_action_resources() {
        for locale in BUNDLED_LOCALES {
            locale.bundle().expect("load both bundled resources");
        }
        let locale = select_locale(BUNDLED_LOCALES, None, ["fr-FR", "en-US"]);
        assert_eq!(locale.id, langid!("fr-FR"));
        let translations = Translations::load(Some("fr-FR")).expect("load bundled French");
        assert_eq!(translations.text("editor-settings-title"), "Paramètres");
        assert_eq!(translations.text("editor-settings-language"), "Langue");
    }
}
