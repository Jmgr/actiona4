use std::{borrow::Cow, cmp::Ordering, rc::Rc};

use action_definition::{
    TranslationKey,
    actions::{ActionDefinition, SummaryFormatter},
    parameters::Parameter,
};
use color_eyre::Result;
use fluent::FluentArgs;
use gpui_kit::{Global, SharedString};
use i18n::{Catalog, Locale};
use icu_collator::{CollatorBorrowed, options::CollatorOptions};

pub static BUNDLED_LOCALES: &[Locale] =
    i18n::bundled_locales!("../../action-definition/locales", "../locales",);

pub fn bundled_locale(tag: &str) -> Option<&'static Locale> {
    i18n::find_locale(BUNDLED_LOCALES, tag)
}

#[derive(Clone)]
pub struct Translations {
    collator: Rc<CollatorBorrowed<'static>>,
    catalog: Catalog,
}

impl Global for Translations {}

impl Translations {
    pub fn load(preferred: Option<&str>) -> Result<Self> {
        let catalog = Catalog::load(BUNDLED_LOCALES, preferred)?;
        let id = catalog
            .language()
            .to_string()
            .parse::<icu_locale_core::Locale>()?;
        let collator = CollatorBorrowed::try_new(id.into(), CollatorOptions::default())?;
        Ok(Self {
            collator: Rc::new(collator),
            catalog,
        })
    }

    pub fn compare_labels(&self, left: &str, right: &str) -> Ordering {
        self.collator.compare(left, right)
    }

    pub fn resolve(&self, key: TranslationKey) -> Option<Cow<'_, str>> {
        self.catalog.resolve(key)
    }

    pub fn resolve_with_args(
        &self,
        key: TranslationKey,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<Cow<'_, str>> {
        self.catalog.resolve_with_args(key, args)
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
        self.catalog.text(message).into_owned().into()
    }
}

#[cfg(test)]
mod tests {
    use action_definition::TranslationKey;
    use fluent::FluentArgs;
    use i18n::{Catalog, langid};

    use super::{BUNDLED_LOCALES, Locale, Translations};

    static FRENCH: Locale = Locale {
        id: langid!("fr"),
        name: "Français",
        resources: &[
            "action-code =\n    .name = Exécuter le code",
            "editor-menu-file =\n    .label = Fichier",
        ],
    };

    #[test]
    fn falls_back_to_english_for_missing_messages_and_attributes() {
        let translations = Catalog::from_locale(&FRENCH, &BUNDLED_LOCALES[0])
            .expect("load French fixture and bundled English");
        let action = TranslationKey::with_attribute("action-code", "name");
        assert_eq!(
            translations.resolve(action).as_deref(),
            Some("Exécuter le code")
        );
        assert_eq!(
            translations.text("editor-settings-title").as_ref(),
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
            resources: &["summary-offset = Décalage { $wrong }"],
            ..FRENCH
        };
        let translations = Catalog::from_locale(&partial_french, &BUNDLED_LOCALES[0])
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
        let translations = Translations::load(Some("fr-FR")).expect("load bundled French");
        assert_eq!(translations.text("editor-settings-title"), "Paramètres");
        assert_eq!(translations.text("editor-settings-language"), "Langue");
    }
}
