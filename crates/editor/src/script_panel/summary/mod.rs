use std::borrow::Cow;

use action_definition::actions::{
    ActionInstance, ActionSummary as _, SummaryFormatter, WithCommonParameters as _,
};
use fluent::FluentArgs;

use crate::translations::Translations;

pub fn input_summary(action: &ActionInstance, translations: &Translations) -> String {
    let mut summary = action_summary(action, translations).unwrap_or_default();
    if let Some(timeout) = action.timeout() {
        if !summary.is_empty() {
            summary.push_str(" · ");
        }
        summary.push_str(&translations.timeout_text(timeout.display_text()));
    }
    summary
}

pub(super) fn action_summary(
    action: &ActionInstance,
    translations: &Translations,
) -> Option<String> {
    let resolve = |key, args: Option<&FluentArgs<'_>>| {
        translations
            .resolve_with_args(key, args)
            .map(Cow::into_owned)
    };
    action.summary(&SummaryFormatter::new(&resolve))
}

#[cfg(test)]
mod tests;
