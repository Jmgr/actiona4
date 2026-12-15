use serde::{Deserialize, Serialize};

use crate::actions::{ActionBranches, ActionSummary, ParameterAvailability, action};

/// Skips to the next iteration of the nearest enclosing loop.
#[action(icon = StepForward, effect = ControlFlow, category = Flow)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[allow(clippy::empty_structs_with_brackets)]
pub struct Continue {}

impl ActionSummary for Continue {}

impl ActionBranches for Continue {}

impl ParameterAvailability for Continue {}
