use std::time::Duration;

use action_definition::{
    actions::{
        ActionInstance, GenerateImage, GenerateJson, GenerateNumber, GenerateText,
        flow::{And, Break, Continue, For, ForEach, Loop, Or, Switch, WaitUntil, WaitWhile, While},
        misc::test::Test,
        mouse::click::Click,
        random::{RandomBranch, RandomInteger, RandomItem, RandomNumber, RandomString},
        system::{Code, Open},
        ui::{Show, message_box::MessageBox},
    },
    parameters::{duration::DurationValue, source_code::SourceCode},
    scriptable::Scriptable,
};
use serde_json::json;

/// Serialize → deserialize → serialize and assert the wire format is stable.
fn assert_roundtrips(instance: &ActionInstance) {
    let json = serde_json::to_value(instance).expect("serialize");
    let back: ActionInstance =
        serde_json::from_value(json.clone()).expect("deserialize what we serialized");
    let json_again = serde_json::to_value(&back).expect("re-serialize");
    assert_eq!(json, json_again, "round-trip changed the wire format");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_unknown_fields_in_parameter_values() {
        use action_definition::parameters::{array::ArrayItem, labelled_branches::LabelledBranch};

        assert!(
            serde_json::from_value::<Scriptable<String>>(json!({
                "mode": "static", "value": "ok", "extra": true
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<ArrayItem>(json!({
                "type": "text", "value": "ok", "extra": true
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<LabelledBranch>(json!({
                "name": "A", "value": "1", "extra": true
            }))
            .is_ok()
        );
    }

    #[test]
    fn click_roundtrips() {
        assert_roundtrips(&ActionInstance::Click(Click::default().into()));
    }

    #[test]
    fn action_parameters_expose_runtime_names() {
        assert_eq!(Click::default().position.name(), "position");
        assert_eq!(MessageBox::default().buttons.name(), "buttons");
    }

    #[test]
    fn sparse_actions_use_action_specific_defaults() {
        let action: ActionInstance =
            serde_json::from_value(json!({ "kind": "for" })).expect("deserialize sparse action");
        let ActionInstance::For(action) = action else {
            panic!("expected for action");
        };

        assert_eq!(action.index_variable.inner(), "i");
    }

    #[test]
    fn message_box_roundtrips() {
        assert_roundtrips(&ActionInstance::MessageBox(MessageBox::default().into()));
    }

    #[test]
    fn code_roundtrips() {
        assert_roundtrips(&ActionInstance::Code(Code::default().into()));
    }

    #[test]
    fn show_roundtrips() {
        assert_roundtrips(&ActionInstance::Show(
            Show {
                value: SourceCode::new("vars.image").into(),
                title: Scriptable::new_static(Some("Screenshot".into())).into(),
            }
            .into(),
        ));
    }

    #[test]
    fn open_action_roundtrips() {
        assert_roundtrips(&ActionInstance::Open(
            Open {
                path: Scriptable::new_script("vars.path").into(),
                with_app: Scriptable::new_static(Some("viewer".into())).into(),
            }
            .into(),
        ));
    }

    #[test]
    fn roundtrips() {
        assert_roundtrips(&ActionInstance::Test(Test::default().into()));
    }

    #[test]
    fn generation_actions_are_portable_and_cannot_override_the_provider_endpoint() {
        for (instance, result) in [
            (
                ActionInstance::GenerateText(GenerateText::default().into()),
                "text",
            ),
            (
                ActionInstance::GenerateNumber(GenerateNumber::default().into()),
                "number",
            ),
            (
                ActionInstance::GenerateJson(GenerateJson::default().into()),
                "json",
            ),
            (
                ActionInstance::GenerateImage(GenerateImage::default().into()),
                "image",
            ),
        ] {
            assert_roundtrips(&instance);
            let mut value = serde_json::to_value(&instance).unwrap();
            assert_eq!(value["connection"], serde_json::json!({"connection":"any"}));
            assert_eq!(value["result"], result);
            assert_eq!(value["metadata"], "");
            value["metadata"] = "info".into();
            assert_eq!(value["model"]["value"], serde_json::Value::Null);
            value["connection"] =
                serde_json::json!({"provider":"gemini","connection":{"named":"Work"}});
            assert_roundtrips(&serde_json::from_value(value.clone()).unwrap());
            value["connection"]["endpoint"] = "https://example.org".into();
            assert!(serde_json::from_value::<ActionInstance>(value).is_err());
        }
    }

    #[test]
    fn and_roundtrips() {
        assert_roundtrips(&ActionInstance::And(And::default().into()));
    }

    #[test]
    fn or_roundtrips() {
        assert_roundtrips(&ActionInstance::Or(Or::default().into()));
    }

    #[test]
    fn break_roundtrips() {
        assert_roundtrips(&ActionInstance::Break(Break::default().into()));
    }

    #[test]
    fn continue_roundtrips() {
        assert_roundtrips(&ActionInstance::Continue(Continue::default().into()));
    }

    #[test]
    fn for_defaults_its_index_variable_to_i() {
        assert_eq!(For::default().index_variable.value().inner(), "i");
    }

    #[test]
    fn for_roundtrips() {
        assert_roundtrips(&ActionInstance::For(For::default().into()));
    }

    #[test]
    fn for_each_defaults_its_item_variable_to_item() {
        assert_eq!(ForEach::default().item_variable.value().inner(), "item");
    }

    #[test]
    fn for_each_roundtrips() {
        assert_roundtrips(&ActionInstance::ForEach(ForEach::default().into()));
    }

    #[test]
    fn wait_until_roundtrips() {
        assert_roundtrips(&ActionInstance::WaitUntil(WaitUntil::default().into()));
    }

    #[test]
    fn wait_while_roundtrips() {
        assert_roundtrips(&ActionInstance::WaitWhile(WaitWhile::default().into()));
    }

    #[test]
    fn random_roundtrips() {
        assert_roundtrips(&ActionInstance::RandomBranch(
            RandomBranch {
                branches: vec!["first".to_owned(), "second".to_owned()].into(),
            }
            .into(),
        ));
    }

    #[test]
    fn random_data_actions_roundtrip() {
        for action in [
            ActionInstance::RandomItem(RandomItem::default().into()),
            ActionInstance::RandomInteger(RandomInteger::default().into()),
            ActionInstance::RandomNumber(RandomNumber::default().into()),
            ActionInstance::RandomString(RandomString::default().into()),
        ] {
            assert_roundtrips(&action);
        }
    }

    #[test]
    fn loop_roundtrips() {
        assert_roundtrips(&ActionInstance::Loop(Loop::default().into()));
    }

    #[test]
    fn while_roundtrips() {
        assert_roundtrips(&ActionInstance::While(While::default().into()));
    }

    #[test]
    fn message_box_wire_format() {
        let json = serde_json::to_value(ActionInstance::MessageBox(MessageBox::default().into()))
            .expect("serialize");

        assert_eq!(
            json,
            json!({
                "kind": "message_box",
                "title": { "mode": "static", "value": null },
                "text": { "mode": "static", "value": "" },
                "buttons": "ok",
                "format": "automatic",
                "icon": { "mode": "static", "value": null },
                "ok_label": { "mode": "static", "value": null },
                "yes_label": { "mode": "static", "value": null },
                "no_label": { "mode": "static", "value": null },
                "cancel_label": { "mode": "static", "value": null },
            })
        );
    }

    #[test]
    fn wire_format() {
        let json =
            serde_json::to_value(ActionInstance::Test(Test::default().into())).expect("serialize");

        assert_eq!(
            json,
            json!({
                "kind": "test",
                "percent": { "mode": "static", "value": 50 },
                "duration": { "mode": "static", "value": "0s" },
            })
        );
    }

    #[test]
    fn code_wire_format() {
        let json =
            serde_json::to_value(ActionInstance::Code(Code::default().into())).expect("serialize");

        assert_eq!(
            json,
            json!({
                "kind": "code",
                "source": "",
                "branches": [],
            })
        );
    }

    #[test]
    fn empty_dynamic_branch_parameters_are_serialized() {
        for (instance, parameter) in [
            (
                ActionInstance::RandomBranch(RandomBranch::default().into()),
                "branches",
            ),
            (ActionInstance::Switch(Switch::default().into()), "cases"),
        ] {
            let json = serde_json::to_value(instance).expect("serialize");
            let object = json
                .as_object()
                .expect("action should serialize as an object");
            assert_eq!(object.get(parameter), Some(&json!([])));
        }
    }

    #[test]
    fn duration_value_wire_format() {
        let duration = DurationValue::new(Duration::new(1, 500_000_000));
        let json = serde_json::to_value(duration).expect("serialize duration");

        assert_eq!(json, json!("1s 500ms"));

        let back: DurationValue = serde_json::from_value(json).expect("deserialize duration");
        assert_eq!(back, duration);
    }

    #[test]
    fn duration_value_accepts_legacy_duration_object() {
        let duration: DurationValue = serde_json::from_value(json!({
            "secs": 1,
            "nanos": 500_000_000,
        }))
        .expect("deserialize legacy duration object");

        assert_eq!(duration, DurationValue::new(Duration::new(1, 500_000_000)));
    }

    #[test]
    fn scriptable_optional_duration_wire_format() {
        let duration: Scriptable<Option<DurationValue>> =
            Scriptable::new_static(Some(DurationValue::new(Duration::from_millis(250))));
        let json = serde_json::to_value(duration).expect("serialize duration parameter");

        assert_eq!(
            json,
            json!({
                "mode": "static",
                "value": "250ms",
            })
        );

        let back: Scriptable<Option<DurationValue>> =
            serde_json::from_value(json).expect("deserialize duration parameter");
        assert!(matches!(
            back,
            Scriptable::Static {
                value: Some(value)
            } if value == DurationValue::new(Duration::from_millis(250))
        ));
    }

    #[test]
    fn duration_parameter_accepts_duration_like_string_value() {
        let action: ActionInstance = serde_json::from_value(json!({
            "kind": "test",
            "percent": { "mode": "static", "value": 0 },
            "duration": { "mode": "static", "value": "1.5s" },
        }))
        .expect("deserialize test action with duration-like value");

        let ActionInstance::Test(test) = action else {
            panic!("expected test action");
        };
        assert!(matches!(
            test.duration.value(),
            Scriptable::Static { value } if *value == DurationValue::new(Duration::from_millis(1_500))
        ));
    }

    #[test]
    fn optional_duration_parameter_accepts_duration_like_number_value() {
        let action: ActionInstance = serde_json::from_value(json!({
            "kind": "click",
            "position": { "mode": "static", "value": null },
            "button": { "mode": "static", "value": "left" },
            "relative_position": { "mode": "static", "value": false },
            "amount": { "mode": "static", "value": null },
            "interval": { "mode": "static", "value": 250 },
            "duration": { "mode": "static", "value": null },
        }))
        .expect("deserialize click action with duration-like value");

        let ActionInstance::Click(click) = action else {
            panic!("expected click action");
        };
        assert!(matches!(
            click.interval.value(),
            Scriptable::Static { value: Some(value) } if *value == DurationValue::new(Duration::from_millis(250))
        ));
        assert!(matches!(
            click.duration.value(),
            Scriptable::Static { value: None }
        ));
    }
}
