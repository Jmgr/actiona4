use std::{fmt, sync::LazyLock};

use dialoguer::theme::{ColorfulTheme, Theme};
use i18n::{Catalog, Locale};

static LOCALES: &[Locale] = i18n::bundled_locales!("../locales");
pub static TRANSLATIONS: LazyLock<Catalog> = LazyLock::new(|| Catalog::configured(LOCALES));

/// Dialoguer accepts y/n in all locales. Keep those key hints and translate the answer.
#[derive(Default)]
pub struct PromptTheme(ColorfulTheme);

impl Theme for PromptTheme {
    fn format_confirm_prompt(
        &self,
        f: &mut dyn fmt::Write,
        prompt: &str,
        default: Option<bool>,
    ) -> fmt::Result {
        let keys = match default {
            Some(true) => "[Y/n]",
            Some(false) => "[y/N]",
            None => "[y/n]",
        };
        write!(
            f,
            "{} {} {} {} ",
            self.0.prompt_prefix,
            self.0.prompt_style.apply_to(prompt),
            self.0.hint_style.apply_to(keys),
            self.0.prompt_suffix
        )
    }

    fn format_confirm_prompt_selection(
        &self,
        f: &mut dyn fmt::Write,
        prompt: &str,
        selection: Option<bool>,
    ) -> fmt::Result {
        write!(
            f,
            "{} {}",
            self.0.success_prefix,
            self.0.prompt_style.apply_to(prompt)
        )?;
        if let Some(yes) = selection {
            let label = TRANSLATIONS.text(if yes { "common-yes" } else { "common-no" });
            write!(
                f,
                " {} {}",
                self.0.success_suffix,
                self.0.values_style.apply_to(label)
            )?;
        }
        Ok(())
    }

    fn format_password_prompt_selection(
        &self,
        f: &mut dyn fmt::Write,
        prompt: &str,
    ) -> fmt::Result {
        self.format_input_prompt_selection(
            f,
            prompt,
            &format!("[{}]", TRANSLATIONS.text("run-hidden")),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_keep_command_names_and_insert_connection_names_literally() {
        for locale in LOCALES {
            let tr = Catalog::from_locale(locale, locale).unwrap();
            let usage = tr.text("run-no-args");
            assert!(usage.contains("actiona-run script.actiona"));
            assert!(usage.contains("actiona-run --help"));
            for key in ["ai-key", "ai-remove", "ai-tested"] {
                let message = tr.format(
                    key,
                    [("provider", "OpenAI".into()), ("name", "Work {2}".into())],
                );
                assert!(message.contains("OpenAI") && message.contains("Work {2}"));
            }
        }
    }
}
