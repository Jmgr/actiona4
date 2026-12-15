use crate::{actions::SummaryFormatter, parameters::ParameterSummary, scriptable::Scriptable};

pub mod button_condition;
pub mod click;
pub mod double_click;
pub mod get_cursor_position;
pub mod move_cursor;
pub mod press;
pub mod release;
pub mod scroll;
pub mod set_cursor_position;
pub mod wait_for_button;
pub mod wait_for_movement;
pub mod wait_for_scroll;

pub use button_condition::ButtonCondition;
pub use click::{Click, MouseButton};
pub use double_click::DoubleClick;
pub use get_cursor_position::GetCursorPosition;
pub use move_cursor::{MoveCursor, Tween};
pub use press::Press;
pub use release::Release;
pub use scroll::Scroll;
pub use set_cursor_position::SetCursorPosition;
pub use wait_for_button::WaitForButton;
pub use wait_for_movement::WaitForMovement;
pub use wait_for_scroll::WaitForScroll;

fn summarize_position(
    format: &SummaryFormatter<'_>,
    position: &impl ParameterSummary,
    relative: Option<&Scriptable<bool>>,
) -> Option<String> {
    let position = position.parameter_summary(format)?;
    match relative {
        None | Some(Scriptable::Static { value: false }) => format.value("summary-at", position),
        Some(Scriptable::Static { value: true }) => format.value("summary-offset", position),
        Some(Scriptable::Script { source }) => match format.expression(source) {
            Some(mode) => format.format(
                "summary-position-with-mode",
                [("position", position.into()), ("mode", mode.into())],
            ),
            None => format.value("summary-position", position),
        },
    }
}
