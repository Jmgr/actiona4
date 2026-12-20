mod button_condition;
mod click;
mod double_click;
mod get_cursor_position;
mod move_cursor;
mod press;
mod release;
mod scroll;
mod set_cursor_position;
mod wait_for_button;
mod wait_for_movement;
mod wait_for_scroll;

#[cfg(test)]
mod tests {
    use action_definition::{
        actions::{Click, DoubleClick, MoveCursor, SummaryFormatter},
        parameters::duration::DurationValue,
    };
    use actiona_core::api::mouse::{ClickOptions, DoubleClickOptions, MoveOptions};

    #[test]
    fn numeric_and_duration_placeholders_match_unset_mouse_options() {
        let click = ClickOptions::default();
        let double = DoubleClickOptions::default();
        let movement = MoveOptions::default();
        let duration = |value| DurationValue::new(value).display_text();
        let format = SummaryFormatter::new(&|_, _| None);
        for (action, id, expected) in [
            (Click::DEFINITION, "amount", click.amount.to_string()),
            (Click::DEFINITION, "interval", duration(click.interval.0)),
            (Click::DEFINITION, "duration", duration(click.duration.0)),
            (DoubleClick::DEFINITION, "delay", duration(double.delay.0)),
            (MoveCursor::DEFINITION, "speed", movement.speed.to_string()),
            (
                MoveCursor::DEFINITION,
                "interval",
                duration(movement.interval.0),
            ),
            (
                MoveCursor::DEFINITION,
                "perlin_scale",
                movement.perlin_scale.to_string(),
            ),
            (
                MoveCursor::DEFINITION,
                "perlin_amplitude",
                movement.perlin_amplitude.to_string(),
            ),
            (
                MoveCursor::DEFINITION,
                "target_randomness",
                movement.target_randomness.to_string(),
            ),
        ] {
            let parameter = action.parameters.iter().find(|p| p.id == id).unwrap();
            let default_value = parameter.default_value.expect("concrete default");
            assert_eq!(
                (default_value.summary)(&format),
                Some(expected),
                "{}.{id}",
                action.id
            );
        }
    }
}
