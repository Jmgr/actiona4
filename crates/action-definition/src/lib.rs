#![allow(unused)] // TMP

use std::borrow::Cow;

use fluent::{FluentArgs, FluentBundle, FluentResource};
use serde::{Deserialize, Serialize};

pub mod actions;
pub mod parameters;
pub mod post_run;
pub mod scriptable;
pub mod tree;

pub const EN_US_FTL: &str = include_str!("../locales/en-US.ftl");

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

    /// Resolve this key against a bundle, formatting the pattern.
    ///
    /// Returns `None` if the message or attribute is missing or fails to format.
    pub fn resolve<'bundle>(
        &self,
        bundle: &'bundle FluentBundle<FluentResource>,
    ) -> Option<Cow<'bundle, str>> {
        self.resolve_with_args(bundle, None)
    }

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
