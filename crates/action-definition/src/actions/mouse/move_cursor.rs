use defaults::mouse as mouse_defaults;
use macros::{ActionEnum, action};
use serde::{Deserialize, Serialize};
use types::Point;

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, SummaryFormatter},
    parameters::duration::DurationValue,
    scriptable::Scriptable,
};

#[derive(ActionEnum, Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tween {
    BackIn,
    BackInOut,
    BackOut,
    BounceIn,
    BounceInOut,
    BounceOut,
    CircIn,
    CircInOut,
    CircOut,
    CubicIn,
    CubicInOut,
    CubicOut,
    ElasticIn,
    ElasticInOut,
    ElasticOut,
    ExpoIn,
    ExpoInOut,
    ExpoOut,
    Linear,
    QuadIn,
    QuadInOut,
    QuadOut,
    QuartIn,
    QuartInOut,
    QuartOut,
    QuintIn,
    QuintInOut,
    QuintOut,
    SineIn,
    SineInOut,
    #[default]
    SineOut,
}

/// Moves the cursor to a position with optional animation settings.
#[action(icon = Move, effect = ChangeState, category = Mouse, timeout = true)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct MoveCursor {
    #[parameter]
    pub position: Scriptable<Point>,

    #[parameter(default_value = mouse_defaults::MOVE_SPEED)]
    pub speed: Scriptable<Option<f64>>,

    #[parameter(searchable = true, default_value = Tween::default())]
    pub tween: Scriptable<Option<Tween>>,

    #[parameter(section = Advanced, default_value = mouse_defaults::PERLIN_SCALE)]
    pub perlin_scale: Scriptable<Option<f64>>,

    #[parameter(section = Advanced, default_value = mouse_defaults::PERLIN_AMPLITUDE)]
    pub perlin_amplitude: Scriptable<Option<f64>>,

    #[parameter(section = Advanced, default_value = mouse_defaults::TARGET_RANDOMNESS)]
    pub target_randomness: Scriptable<Option<f64>>,

    #[parameter(section = Advanced, default_value = DurationValue::new(mouse_defaults::MOVE_INTERVAL))]
    pub interval: Scriptable<Option<DurationValue>>,
}

impl ActionSummary for MoveCursor {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        super::summarize_position(format, &self.position, None)
    }
}

impl ActionBranches for MoveCursor {}

impl ParameterAvailability for MoveCursor {}
