use std::ops::{Deref, DerefMut};

use const_default::ConstDefault;
use macros::Parameter;
use serde::{Deserialize, Serialize, de};

use super::{
    Param, ParameterSummary,
    branches::{BranchNameError, Branches},
    source_code::SourceCode,
};
use crate::actions::SummaryFormatter;

/// A named branch together with the expression that selects it.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct LabelledBranch {
    pub name: String,
    pub value: SourceCode,
}

impl LabelledBranch {
    pub fn new(name: impl Into<String>, value: impl Into<SourceCode>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

/// User-defined branches that each carry a label value.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct LabelledBranches(#[serde(deserialize_with = "deserialize_cases")] Vec<LabelledBranch>);

#[derive(Debug, thiserror::Error)]
pub enum CaseError {
    #[error(transparent)]
    Name(#[from] BranchNameError),
    #[error("empty case expression at index {0}")]
    EmptyExpression(usize),
}

fn deserialize_cases<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<LabelledBranch>, D::Error> {
    let cases = Vec::<LabelledBranch>::deserialize(deserializer)?;
    LabelledBranches::validate(&cases).map_err(de::Error::custom)?;
    Ok(cases)
}

impl LabelledBranches {
    pub fn validate(cases: &[LabelledBranch]) -> Result<(), CaseError> {
        Branches::validate(cases.iter().map(|case| case.name.as_str()))?;
        if let Some(index) = cases
            .iter()
            .position(|case| case.value.inner().trim().is_empty())
        {
            return Err(CaseError::EmptyExpression(index));
        }
        Ok(())
    }

    pub fn new(branches: impl Into<Vec<LabelledBranch>>) -> Self {
        Self(branches.into())
    }
}

impl From<Vec<LabelledBranch>> for LabelledBranches {
    fn from(branches: Vec<LabelledBranch>) -> Self {
        Self::new(branches)
    }
}

impl<N> From<Vec<LabelledBranch>> for Param<LabelledBranches, N> {
    fn from(branches: Vec<LabelledBranch>) -> Self {
        Self::new(branches.into())
    }
}

#[must_use]
pub fn is_empty<N>(branches: &Param<LabelledBranches, N>) -> bool {
    branches.is_empty()
}

impl Deref for LabelledBranches {
    type Target = [LabelledBranch];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for LabelledBranches {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl ParameterSummary for LabelledBranches {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        None
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = LabelledBranches)]
pub struct LabelledBranchesParameter;
