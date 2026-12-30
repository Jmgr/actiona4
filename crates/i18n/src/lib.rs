//! Fluent catalogs shared by Actiona applications. Each application embeds its own resources.

use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

use color_eyre::{Result, eyre::eyre};
use fluent::{FluentArgs, FluentResource, concurrent::FluentBundle};
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use unic_langid::LanguageIdentifier;
pub use unic_langid::langid;

/// A reference to a Fluent message, optionally one of its attributes.
///
/// Fluent groups related strings under a single message with `.attributes`,
/// so a parameter's name and description share one message id:
///
/// ```ftl
/// action-message-box-title =
///     .name = Title
///     .description = The title of the message box
/// ```
///
/// `TranslationKey::with_attribute("action-message-box-title", "name")` resolves
/// the `.name` attribute of that message.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TranslationKey {
    pub id: &'static str,
    pub attribute: Option<&'static str>,
}

impl TranslationKey {
    /// A message with no attribute (resolves the message's own value).
    #[must_use]
    pub const fn new(id: &'static str) -> Self {
        Self {
            id,
            attribute: None,
        }
    }

    /// One of a message's attributes (e.g. `.name`, `.description`).
    #[must_use]
    pub const fn with_attribute(id: &'static str, attribute: &'static str) -> Self {
        Self {
            id,
            attribute: Some(attribute),
        }
    }

    #[must_use]
    /// Resolve this key against a bundle, formatting the pattern.
    ///
    /// Returns `None` if the message or attribute is missing or fails to format.
    pub fn resolve<'bundle>(
        &self,
        bundle: &'bundle FluentBundle<FluentResource>,
    ) -> Option<Cow<'bundle, str>> {
        self.resolve_with_args(bundle, None)
    }

    #[must_use]
    /// Resolves this key with the supplied Fluent message arguments.
    pub fn resolve_with_args<'bundle>(
        &self,
        bundle: &'bundle FluentBundle<FluentResource>,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<Cow<'bundle, str>> {
        let message = bundle.get_message(self.id)?;
        let pattern = match self.attribute {
            Some(attribute) => message.get_attribute(attribute)?.value(),
            None => message.value()?,
        };

        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, args, &mut errors);
        errors.is_empty().then_some(text)
    }
}

#[derive(Eq, PartialEq)]
pub struct Locale {
    pub id: LanguageIdentifier,
    pub name: &'static str,
    pub resources: &'static [&'static str],
}

impl AsRef<LanguageIdentifier> for Locale {
    fn as_ref(&self) -> &LanguageIdentifier {
        &self.id
    }
}

impl Locale {
    pub fn bundle(&self) -> Result<FluentBundle<FluentResource>> {
        let mut bundle = FluentBundle::new_concurrent(vec![self.id.clone()]);
        for source in self.resources {
            let resource = FluentResource::try_new((*source).to_owned())
                .map_err(|(_, errors)| eyre!("invalid translations for {}: {errors:?}", self.id))?;
            bundle
                .add_resource(resource)
                .map_err(|errors| eyre!("cannot add translations for {}: {errors:?}", self.id))?;
        }
        Ok(bundle)
    }
}

pub const COMMON_EN_US: &str = include_str!("../locales/en-US.ftl");
pub const COMMON_FR_FR: &str = include_str!("../locales/fr-FR.ftl");

/// Bundle the common messages and one Fluent file per directory for each language.
/// Paths are relative to the file invoking this macro. English is the fallback.
#[macro_export]
macro_rules! bundled_locales {
    ($($directory:literal),* $(,)?) => {
        &[
            $crate::Locale {
                id: $crate::langid!("en-US"),
                name: "English (United States)",
                resources: &[$crate::COMMON_EN_US, $(include_str!(concat!($directory, "/en-US.ftl"))),*],
            },
            $crate::Locale {
                id: $crate::langid!("fr-FR"),
                name: "Français (France)",
                resources: &[$crate::COMMON_FR_FR, $(include_str!(concat!($directory, "/fr-FR.ftl"))),*],
            },
        ]
    };
}

#[must_use]
pub fn find_locale<'a>(locales: &'a [Locale], tag: &str) -> Option<&'a Locale> {
    let id: LanguageIdentifier = tag.parse().ok()?;
    locales.iter().find(|locale| locale.id == id)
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
pub struct Catalog {
    localized: Option<Arc<FluentBundle<FluentResource>>>,
    fallback: Arc<FluentBundle<FluentResource>>,
}

/// Shared labels for applications and native dialogs without a GPUI context.
pub static COMMON: LazyLock<Catalog> = LazyLock::new(|| Catalog::configured(bundled_locales!()));

impl Catalog {
    /// Load embedded translations in the startup language. Applications with a live
    /// language selector can call load with the newly selected tag instead.
    pub fn configured(locales: &[Locale]) -> Self {
        static PREFERRED: LazyLock<Option<String>> =
            LazyLock::new(config::CommonSettings::preferred_language);
        Self::load(locales, PREFERRED.as_deref()).expect("valid bundled translations")
    }

    #[must_use]
    pub fn format<const N: usize>(
        &self,
        message: &'static str,
        args: [(&str, String); N],
    ) -> String {
        let args = FluentArgs::from_iter(args);
        self.resolve_with_args(TranslationKey::new(message), Some(&args))
            .unwrap_or(Cow::Borrowed(message))
            .into_owned()
    }

    pub fn load(locales: &[Locale], preferred: Option<&str>) -> Result<Self> {
        let fallback = locales.first().ok_or_else(|| eyre!("no bundled locales"))?;
        let locale = select_locale(locales, preferred, sys_locale::get_locales());
        Self::from_locale(locale, fallback)
    }

    pub fn from_locale(locale: &Locale, fallback: &Locale) -> Result<Self> {
        let localized = if locale.id == fallback.id {
            None
        } else {
            Some(Arc::new(locale.bundle()?))
        };
        Ok(Self {
            localized,
            fallback: Arc::new(fallback.bundle()?),
        })
    }

    #[must_use]
    pub fn language(&self) -> &LanguageIdentifier {
        &self.localized.as_ref().unwrap_or(&self.fallback).locales[0]
    }

    #[must_use]
    pub fn text(&self, message: &'static str) -> Cow<'_, str> {
        self.resolve(TranslationKey::new(message))
            .unwrap_or(Cow::Borrowed(message))
    }

    #[must_use]
    pub fn resolve(&self, key: TranslationKey) -> Option<Cow<'_, str>> {
        self.resolve_with_args(key, None)
    }

    #[must_use]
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_labels_are_available_in_every_language() {
        for locale in bundled_locales!() {
            let tr = Catalog::from_locale(locale, locale).unwrap();
            for key in [
                "common-ok",
                "common-cancel",
                "common-yes",
                "common-no",
                "crash-title",
                "crash-description",
                "tray-quit",
                "selection-title",
            ] {
                assert_ne!(tr.text(key), key, "missing {key} in {}", locale.id);
            }
            let label = tr.format("tray-quit-hotkey", [("hotkey", "Ctrl+F1".into())]);
            assert!(label.contains(tr.text("tray-quit").as_ref()) && label.contains("Ctrl+F1"));
        }
    }

    #[test]
    fn selects_explicit_and_system_languages_with_english_as_default() {
        let locales = bundled_locales!();
        assert_eq!(
            select_locale(locales, Some("EN-us"), ["fr-CA"]).id,
            langid!("en-US")
        );
        assert_eq!(select_locale(locales, None, ["fr-CA"]).id, langid!("fr-FR"));
        assert_eq!(
            select_locale(locales, Some("de-DE"), ["bad locale", "fr-CA"]).id,
            langid!("fr-FR")
        );
        assert_eq!(
            select_locale(locales, Some("bad locale"), ["ja-JP"]).id,
            langid!("en-US")
        );
    }
}
