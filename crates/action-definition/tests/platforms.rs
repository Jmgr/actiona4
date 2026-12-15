#[cfg(test)]
mod tests {
    use action_definition::{
        actions::{
            clipboard::{
                ClearClipboard, GetClipboardText, SetClipboardText, WaitForClipboardChanged,
            },
            mouse::click::Click,
        },
        parameters::ParameterKind,
    };
    use types::platform::{PlatformConstraint, PlatformKind};

    #[test]
    fn unconstrained_action_and_parameters_are_supported_everywhere() {
        assert!(Click::DEFINITION.platforms.is_unconstrained());
        for parameter in Click::DEFINITION.parameters {
            assert!(
                parameter.platforms.is_unconstrained(),
                "parameter {} should be unconstrained",
                parameter.id
            );
        }
    }

    #[test]
    fn clipboard_actions_expose_the_same_linux_only_mode() {
        for definition in [
            ClearClipboard::DEFINITION,
            GetClipboardText::DEFINITION,
            SetClipboardText::DEFINITION,
            WaitForClipboardChanged::DEFINITION,
        ] {
            let mode = definition
                .parameters
                .iter()
                .find(|parameter| parameter.id == "mode")
                .expect("clipboard mode parameter");
            assert!(matches!(
                mode.platforms.0,
                [PlatformConstraint::Only(PlatformKind::Linux)]
            ));

            let ParameterKind::Enum(settings) = &mode.kind else {
                panic!("expected an enum parameter");
            };
            let [clipboard, selection] = settings.variants else {
                panic!("expected both clipboard modes");
            };
            assert_eq!(clipboard.id, "clipboard");
            assert!(clipboard.platforms.is_unconstrained());
            assert_eq!(selection.id, "selection");
            assert!(matches!(
                selection.platforms.0,
                [PlatformConstraint::Only(PlatformKind::Linux)]
            ));
        }
    }
}
