use serde::{Deserialize, Serialize};

use crate::actions::{ActionBranches, ActionSummary, ParameterAvailability, action};

/// Leaves the nearest enclosing loop.
#[action(icon = ArrowRightFromLine, effect = ControlFlow, category = Flow)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[allow(clippy::empty_structs_with_brackets)]
pub struct Break {}

impl ActionSummary for Break {}

impl ActionBranches for Break {}

impl ParameterAvailability for Break {}
