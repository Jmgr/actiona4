use macros::action;
use serde::{Deserialize, Serialize};

use crate::actions::{ActionBranches, ActionSummary, ParameterAvailability};

/// Waits for mouse cursor movement.
#[action(
    icon = Radar,
    effect = ReadState,
    category = Mouse,
    timeout = true,
    waitable = true
)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[allow(clippy::empty_structs_with_brackets)]
pub struct WaitForMovement {}

impl ActionSummary for WaitForMovement {}

impl ActionBranches for WaitForMovement {}

impl ParameterAvailability for WaitForMovement {}
