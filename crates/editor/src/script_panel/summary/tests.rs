use action_definition::{
    actions::{
        click::Click, clipboard::ClipboardMode, marker::Marker, message_box::MessageBox,
        set_text::SetClipboardText, wait::Wait, wait_until::WaitUntil,
    },
    parameters::variable::Variable,
    scriptable::Scriptable,
};
use types::point;

use super::*;

fn summary(action: &ActionInstance, locale: &str) -> Option<String> {
    let translations = Translations::load(Some(locale)).unwrap();
    action_summary(action, &translations).map(|text| text.replace(['\u{2068}', '\u{2069}'], ""))
}

#[test]
fn generate_text_summary_omits_prompts_and_instructions() {
    use action_definition::actions::GenerateText;
    let action = ActionInstance::GenerateText(
        GenerateText {
            model: Scriptable::new_static(Some("demo-model".to_owned())).into(),
            prompt: Scriptable::new_static("private prompt").into(),
            system_instructions: Scriptable::new_static(Some("private instructions".to_owned()))
                .into(),
            ..Default::default()
        }
        .into(),
    );
    for (locale, target) in [("en-US", "Any connection"), ("fr-FR", "Toute connexion")] {
        let label = summary(&action, locale).unwrap();
        assert!(
            label.contains(target) && label.contains("demo-model") && label.contains("text"),
            "{label}"
        );
        assert!(!label.contains("private"));
    }
}

#[test]
fn localizes_click_mode_and_only_shows_primary_parameters() {
    let click = Click {
        position: Scriptable::new_static(Some(point(10, 20))).into(),
        relative_position: Scriptable::new_static(true).into(),
        amount: Scriptable::new_static(Some(2_i64)).into(),
        interval: Scriptable::new_script("interval()").into(),
        duration: Scriptable::new_script("duration()").into(),
        ..Click::default()
    };
    let action = ActionInstance::Click(click.clone().into());
    assert_eq!(
        summary(&action, "en-US").as_deref(),
        Some("Left · Offset (10, 20) · ×2")
    );
    assert_eq!(
        summary(&action, "fr-FR").as_deref(),
        Some("Gauche · Décalage (10, 20) · ×2")
    );

    let action = ActionInstance::Click(
        Click {
            relative_position: Scriptable::new_script("useOffset()").into(),
            amount: Scriptable::new_static(Some(0_i64)).into(),
            ..click
        }
        .into(),
    );
    assert_eq!(
        summary(&action, "en-US").as_deref(),
        Some("Left · Position (10, 20) (relative = useOffset()) · ×0")
    );
    let action = ActionInstance::Click(Click::default().into());
    assert_eq!(summary(&action, "en-US").as_deref(), Some("Left"));
}

#[test]
fn distinguishes_clipboard_literals_from_expressions() {
    use action_definition::actions::get_text::GetClipboardText;

    for (text, expected) in [
        (Scriptable::new_static("buildText()"), "“buildText()”"),
        (Scriptable::new_script("buildText()"), "= buildText()"),
        (Scriptable::new_static(""), "“”"),
        (Scriptable::new_static("  "), "“  ”"),
    ] {
        let action = ActionInstance::SetClipboardText(
            SetClipboardText {
                text: text.into(),
                ..SetClipboardText::default()
            }
            .into(),
        );
        assert_eq!(summary(&action, "en-US").as_deref(), Some(expected));
    }

    let action = ActionInstance::GetClipboardText(
        GetClipboardText {
            result: Variable::new("text").into(),
            mode: Scriptable::new_static(ClipboardMode::Selection).into(),
        }
        .into(),
    );
    assert_eq!(
        summary(&action, "fr-FR").as_deref(),
        Some("→ text · Sélection")
    );
}

#[test]
fn formats_waits_and_omits_blank_values() {
    let wait = ActionInstance::Wait(Wait::default().into());
    assert_eq!(summary(&wait, "en-US").as_deref(), Some("500 ms"));
    let condition = ActionInstance::WaitUntil(WaitUntil::default().into());
    assert_eq!(summary(&condition, "en-US").as_deref(), Some("false"));
    let message = ActionInstance::MessageBox(
        MessageBox {
            text: Scriptable::new_script("   ").into(),
            title: Scriptable::new_static(Some("Title".to_owned())).into(),
            ..MessageBox::default()
        }
        .into(),
    );
    assert_eq!(summary(&message, "en-US").as_deref(), Some("“Title”"));
    assert_eq!(
        summary(&ActionInstance::Marker(Marker::default().into()), "en-US"),
        None
    );
}

#[test]
fn if_and_switch_show_source_without_a_mode_prefix() {
    use action_definition::{
        actions::{If, Switch},
        parameters::source_code::SourceCode,
    };

    let condition = If {
        value: SourceCode::new("true").into(),
    };
    let switch = Switch {
        value: SourceCode::new("vars.selected").into(),
        ..Switch::default()
    };
    assert_eq!(
        summary(&ActionInstance::If(condition.into()), "en-US").as_deref(),
        Some("true")
    );
    assert_eq!(
        summary(&ActionInstance::Switch(switch.into()), "en-US").as_deref(),
        Some("vars.selected")
    );
}
