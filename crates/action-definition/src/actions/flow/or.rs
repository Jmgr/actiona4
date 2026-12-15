use serde::{Deserialize, Serialize};

use crate::{
    actions::{ActionBranches, ActionSummary, ParameterAvailability, action},
    parameters::action_list::ActionList,
    tree::BranchKind,
};

/// Waits until one input completes, then continues through that input's
/// positional handler branch.
#[action(icon = ListCheck, effect = ControlFlow, category = Flow, timeout = true)]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Or {
    #[parameter]
    pub inputs: ActionList,
}

impl ActionSummary for Or {}

impl ActionBranches for Or {
    fn action_branches(&self) -> Vec<BranchKind> {
        self.inputs
            .iter()
            .enumerate()
            .map(|(index, _)| BranchKind::Named(index.to_string()))
            .collect()
    }
}

impl ParameterAvailability for Or {}
