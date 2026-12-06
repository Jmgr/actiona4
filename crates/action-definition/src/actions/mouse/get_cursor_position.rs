use macros::action;
use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ParameterAvailability},
    parameters::variable::Variable,
};

/// Stores the current cursor position in a script variable.
#[action(icon = LocateFixed, effect = ReadState, category = Mouse)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct GetCursorPosition {
    #[parameter]
    pub result: Variable,
}

impl ActionBranches for GetCursorPosition {}

impl ParameterAvailability for GetCursorPosition {}
