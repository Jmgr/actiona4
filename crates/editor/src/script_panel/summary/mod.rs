use std::borrow::Cow;

use action_definition::actions::{ActionInstance, ActionSummary as _, SummaryFormatter};
use fluent::FluentArgs;

use crate::translations::Translations;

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
