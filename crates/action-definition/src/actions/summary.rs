use fluent::{FluentArgs, FluentValue};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::TranslationKey;

type FluentResolver<'a> = dyn Fn(TranslationKey, Option<&FluentArgs<'_>>) -> Option<String> + 'a;

/// Formats a summary using the locale and fallback supplied by the caller.
pub struct SummaryFormatter<'a> {
    resolve: &'a FluentResolver<'a>,
}

impl<'a> SummaryFormatter<'a> {
    pub fn new(resolve: &'a FluentResolver<'a>) -> Self {
        Self { resolve }
    }

    pub(crate) fn resolve(&self, key: TranslationKey) -> Option<String> {
        (self.resolve)(key, None)
    }

    pub(crate) fn format<const N: usize>(
        &self,
        id: &'static str,
        arguments: [(&'static str, FluentValue<'_>); N],
    ) -> Option<String> {
        let args = FluentArgs::from_iter(arguments);
        (self.resolve)(TranslationKey::new(id), Some(&args))
    }

    pub(crate) fn value<'value>(
        &self,
        id: &'static str,
        value: impl Into<FluentValue<'value>>,
    ) -> Option<String> {
        self.format(id, [("value", value.into())])
    }

    pub(super) fn label(&self, id: &'static str, value: Option<String>) -> Option<String> {
        self.value(id, value?)
    }

    pub(super) fn join<const N: usize>(&self, values: [Option<String>; N]) -> Option<String> {
        let mut values = values.into_iter().flatten();
        let first = values.next()?;
        values.try_fold(first, |left, right| {
            self.format(
                "summary-pair",
                [("first", left.into()), ("second", right.into())],
            )
        })
    }

    pub(crate) fn expression(&self, source: &str) -> Option<String> {
        let source = source.trim();
        if source.is_empty() {
            return None;
        }
        self.value("summary-expression", truncate_to_first_line(source))
    }

    pub(crate) fn quoted_text(&self, text: &str) -> Option<String> {
        self.value("summary-quoted-text", truncate_to_first_line(text))
    }
}

pub fn truncate_to_first_line(text: &str) -> String {
    const MAX_GRAPHEMES: usize = 96;

    let first_line = text.split_once(['\r', '\n', '\u{0085}', '\u{2028}', '\u{2029}']);
    let line = first_line.map_or(text, |(line, _)| line);
    let mut graphemes = line.grapheme_indices(true);
    // Reserve room for the ellipsis when another line or grapheme is omitted.
    let ellipsis_boundary = graphemes.nth(MAX_GRAPHEMES - 1);
    if first_line.is_none() && graphemes.next().is_none() {
        return line.to_owned();
    }
    let prefix =
        ellipsis_boundary.map_or(line, |(end, _)| line.get(..end).expect("grapheme boundary"));
    format!("{prefix}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_text_on_grapheme_boundaries() {
        assert_eq!(
            truncate_to_first_line("café   \r\n second line"),
            "café   …"
        );
        assert_eq!(truncate_to_first_line("\nsecond line"), "…");
        for grapheme in ["界", "e\u{301}", "👩‍💻"] {
            let at_limit = grapheme.repeat(96);
            assert_eq!(truncate_to_first_line(&at_limit), at_limit);
            let expected = format!("{}…", grapheme.repeat(95));
            assert_eq!(
                truncate_to_first_line(&format!("{at_limit}\nsecond line")),
                expected
            );
            assert_eq!(
                truncate_to_first_line(&format!("{at_limit}{grapheme}")),
                expected
            );
        }
    }
}
