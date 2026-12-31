use gpui_kit::{Global, SharedString};
use i18n::{Catalog, Locale};

static BUNDLED_LOCALES: &[Locale] = i18n::bundled_locales!("../locales");

pub struct Translations(Catalog);

impl Global for Translations {}

impl Translations {
    pub fn configured() -> Self {
        Self(Catalog::configured(BUNDLED_LOCALES))
    }

    #[cfg(test)]
    pub fn load(preferred: Option<&str>) -> color_eyre::Result<Self> {
        Catalog::load(BUNDLED_LOCALES, preferred).map(Self)
    }

    pub fn text(&self, key: &'static str) -> SharedString {
        self.0.text(key).into_owned().into()
    }
}

#[cfg(test)]
mod tests {
    use i18n::TranslationKey;

    use super::*;

    #[test]
    fn all_dialog_labels_are_translated_without_fallback() {
        for locale in BUNDLED_LOCALES {
            let bundle = locale.bundle().unwrap();
            for key in [
                "common-ok",
                "common-yes",
                "common-no",
                "common-cancel",
                "ui-copy",
                "ui-fit",
                "ui-save-as",
                "ui-save-failed",
            ] {
                assert!(
                    TranslationKey::new(key)
                        .resolve(&bundle)
                        .is_some_and(|s| !s.is_empty()),
                    "missing {key} in {}",
                    locale.id
                );
            }
        }
    }
}
