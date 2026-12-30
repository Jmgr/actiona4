use crate::actions::SummaryFormatter;

pub trait ParameterSummary {
    /// Formats the stored value without evaluating any script expressions.
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String>;
}

impl<T: ParameterSummary> ParameterSummary for Option<T> {
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.as_ref()?.parameter_summary(format)
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use fluent::{FluentArgs, FluentResource, concurrent::FluentBundle};

    use super::*;
    use crate::{
        EN_US_FTL, TranslationKey,
        parameters::{Param, label::Label, variable::Variable},
        scriptable::Scriptable,
    };

    #[test]
    fn keeps_full_label_and_variable_names() {
        let format = SummaryFormatter::new(&|_, _| None);
        let name = "a".repeat(120);
        let label = Label::new(name.clone());
        let variable = Variable::new(name.clone());

        assert_eq!(
            label.parameter_summary(&format).as_deref(),
            Some(name.as_str())
        );
        assert_eq!(
            variable.parameter_summary(&format).as_deref(),
            Some(name.as_str())
        );
        assert_eq!(Label::new("   ").parameter_summary(&format), None);
        assert_eq!(Variable::default().parameter_summary(&format), None);
    }

    #[test]
    fn formats_wrapped_literals_and_scripts() {
        type Text = Param<Scriptable<Option<String>>, ()>;
        let resource = FluentResource::try_new(EN_US_FTL.to_owned()).unwrap();
        let mut bundle = FluentBundle::new_concurrent(Vec::new());
        bundle.set_use_isolating(false);
        bundle.add_resource(resource).unwrap();
        let resolve = |key: TranslationKey, args: Option<&FluentArgs<'_>>| {
            key.resolve_with_args(&bundle, args).map(Cow::into_owned)
        };
        let format = SummaryFormatter::new(&resolve);

        assert!(Text::default().parameter_summary(&format).is_none());
        let literal = Text::new(Scriptable::new_static(Some(String::new())));
        assert_eq!(literal.parameter_summary(&format).as_deref(), Some("“”"));
        let script = Text::new(Scriptable::new_script("  buildText()  "));
        assert_eq!(
            script.parameter_summary(&format).as_deref(),
            Some("= buildText()")
        );
        let blank = Text::new(Scriptable::new_script(" \n\t"));
        assert!(blank.parameter_summary(&format).is_none());
    }
}
