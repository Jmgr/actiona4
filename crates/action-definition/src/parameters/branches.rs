use std::{
    collections::HashSet,
    ops::{Deref, DerefMut},
};

use const_default::ConstDefault;
use macros::Parameter;
use serde::{Deserialize, Serialize, de};

use crate::{
    actions::SummaryFormatter,
    parameters::{Param, ParameterSummary},
};

/// User-defined branch names.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Branches(#[serde(deserialize_with = "deserialize_names")] Vec<String>);

#[derive(Debug, thiserror::Error)]
pub enum BranchNameError {
    #[error("empty branch name at index {0}")]
    Empty(usize),
    #[error("duplicate branch name at index {0}")]
    Duplicate(usize),
}

fn deserialize_names<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    Branches::validate(names.iter().map(String::as_str)).map_err(de::Error::custom)?;
    Ok(names)
}

impl Branches {
    /// Names must be unique after trimming whitespace. Case is significant.
    pub fn validate<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<(), BranchNameError> {
        let mut seen = HashSet::new();
        for (index, name) in names.into_iter().map(str::trim).enumerate() {
            if name.is_empty() {
                return Err(BranchNameError::Empty(index));
            }
            if !seen.insert(name) {
                return Err(BranchNameError::Duplicate(index));
            }
        }
        Ok(())
    }

    pub fn new(branches: impl Into<Vec<String>>) -> Self {
        Self(branches.into())
    }
}

impl From<Vec<String>> for Branches {
    fn from(branches: Vec<String>) -> Self {
        Self::new(branches)
    }
}

impl<N> From<Vec<String>> for Param<Branches, N> {
    fn from(branches: Vec<String>) -> Self {
        Self::new(branches.into())
    }
}

#[must_use]
pub fn is_empty<N>(branches: &Param<Branches, N>) -> bool {
    branches.is_empty()
}

impl Deref for Branches {
    type Target = [String];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Branches {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl ParameterSummary for Branches {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        None
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = Branches)]
pub struct BranchesParameter;
