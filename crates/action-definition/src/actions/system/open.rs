use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter, action},
    parameters::{ParameterSummary, text::PathPicker},
    scriptable::Scriptable,
};

/// Opens a file, folder or URL in the default application or a chosen program.
#[action(icon = ExternalLink, effect = ExternalSystem, category = System)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Open {
    #[parameter(picker = Some(PathPicker::FileOrFolder))]
    pub path: Scriptable<String>,

    #[parameter(section = Advanced, picker = Some(PathPicker::File))]
    pub with_app: Scriptable<Option<String>>,
}

impl ActionSummary for Open {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        format.join([
            self.path.summarize(format, |path| {
                if path.is_empty() {
                    return None;
                }
                format.quoted_text(path)
            }),
            self.with_app.parameter_summary(format),
        ])
    }
}

impl ActionBranches for Open {}

impl ParameterAvailability for Open {}
