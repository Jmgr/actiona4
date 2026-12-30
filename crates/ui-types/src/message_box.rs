use serde::{Deserialize, Serialize};
use strum::EnumIs;

/// How the UI extension interprets message text.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum MessageBoxFormat {
    #[default]
    PlainText,
    Html,
    Markdown,
}

/// Icon shown in a message box.
#[derive(Clone, Copy, Debug, Default, Deserialize, EnumIs, Eq, PartialEq, Serialize)]
pub enum MessageBoxIcon {
    #[default]
    Info,
    Warning,
    Error,
}

/// Set of buttons shown in a message box.
#[derive(Clone, Copy, Debug, Default, Deserialize, EnumIs, Eq, PartialEq, Serialize)]
pub enum MessageBoxButtons {
    #[default]
    Ok,
    OkCancel,
    YesNo,
    YesNoCancel,
}

impl MessageBoxButtons {
    #[must_use]
    pub const fn has_cancel(self) -> bool {
        matches!(self, Self::OkCancel | Self::YesNoCancel)
    }

    #[must_use]
    pub const fn has_no(self) -> bool {
        matches!(self, Self::YesNo | Self::YesNoCancel)
    }

    /// The result reported when the user closes the dialog without pressing a button: Cancel if
    /// that button is shown, otherwise No, otherwise Ok.
    #[must_use]
    pub const fn dismissed_result(self) -> MessageBoxResult {
        if self.has_cancel() {
            MessageBoxResult::Cancel
        } else if self.has_no() {
            MessageBoxResult::No
        } else {
            MessageBoxResult::Ok
        }
    }

    /// The result of the affirmative button (OK or Yes).
    #[must_use]
    pub const fn accepted_result(self) -> MessageBoxResult {
        match self {
            Self::Ok | Self::OkCancel => MessageBoxResult::Ok,
            Self::YesNo | Self::YesNoCancel => MessageBoxResult::Yes,
        }
    }
}

/// Overrides the label of a button, if that button is shown.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ButtonLabels {
    pub ok: Option<String>,
    pub cancel: Option<String>,
    pub yes: Option<String>,
    pub no: Option<String>,
}

/// Native dialogs use plain text. The UI extension supplies a sequence of text and image parts.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct MessageBoxOptions<T = String> {
    pub title: String,
    pub text: T,
    pub icon: MessageBoxIcon,
    pub buttons: MessageBoxButtons,
    pub labels: ButtonLabels,
}

/// The button the user pressed. Closing the dialog without pressing a button is reported as
/// [`MessageBoxButtons::dismissed_result`].
#[derive(Clone, Copy, Debug, Deserialize, EnumIs, Eq, PartialEq, Serialize)]
pub enum MessageBoxResult {
    Ok,
    Cancel,
    Yes,
    No,
}

#[cfg(test)]
mod tests {
    use super::{MessageBoxButtons as Buttons, MessageBoxResult as Answer};

    #[test]
    fn acceptance_and_dismissal_follow_the_available_buttons() {
        for (buttons, accepted, dismissed) in [
            (Buttons::Ok, Answer::Ok, Answer::Ok),
            (Buttons::OkCancel, Answer::Ok, Answer::Cancel),
            (Buttons::YesNo, Answer::Yes, Answer::No),
            (Buttons::YesNoCancel, Answer::Yes, Answer::Cancel),
        ] {
            assert_eq!(buttons.accepted_result(), accepted);
            assert_eq!(buttons.dismissed_result(), dismissed);
        }
    }
}
