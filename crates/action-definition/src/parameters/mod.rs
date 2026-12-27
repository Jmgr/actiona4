use std::{fmt, marker::PhantomData, ops::Deref};

use serde::{Deserialize, Serialize};
use types::platform::Platforms;

use crate::{
    TranslationKey,
    actions::SummaryFormatter,
    parameters::{
        action_list::ActionListParameter, array::ArrayParameter, boolean::BooleanParameter,
        branches::BranchesParameter, decimal::DecimalParameter, duration::DurationParameter,
        enumeration::EnumParameter, integer::IntegerParameter, label::LabelParameter,
        labelled_branches::LabelledBranchesParameter, position::PositionParameter,
        source_code::SourceCodeParameter, text::TextParameter,
        unsigned_integer::UnsignedIntegerParameter, variable::VariableParameter,
    },
    scriptable::Scriptable,
};

pub mod action_list;
pub mod ai_connection;
pub mod array;
pub mod boolean;
pub mod branches;
pub mod decimal;
pub mod duration;
pub mod enumeration;
pub mod integer;
pub mod label;
pub mod labelled_branches;
pub mod position;
pub mod source_code;
mod summary;
pub mod text;
pub mod unsigned_integer;
pub mod validation;
pub mod variable;

pub use summary::ParameterSummary;

#[derive(Debug)]
pub enum ParameterKind {
    AiConnection(ai_connection::AiConnectionParameter),
    /// A list of actions used as inputs to a flow action.
    ActionList(ActionListParameter),
    /// A list of typed items or a script expression that returns an array.
    Array(ArrayParameter),
    /// A true-or-false value.
    Boolean(BooleanParameter),
    /// User-defined branch names.
    Branches(BranchesParameter),
    /// A signed whole number.
    Integer(IntegerParameter),
    /// A point on the screen.
    Position(PositionParameter),
    /// A plain text value.
    Text(TextParameter),
    /// Source code evaluated by the script engine.
    SourceCode(SourceCodeParameter),
    /// One value chosen from a fixed set.
    Enum(EnumParameter),
    /// A span of time.
    Duration(DurationParameter),
    /// A signed decimal number.
    Decimal(DecimalParameter),
    /// A label that identifies an action-tree location.
    Label(LabelParameter),
    /// User-defined branches that each carry a label value.
    LabelledBranches(LabelledBranchesParameter),
    /// A non-negative whole number.
    UnsignedInteger(UnsignedIntegerParameter),
    /// A script variable name.
    Variable(VariableParameter),
}

/// Parameter groups use stable Fluent message IDs, independent of the display language.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ParameterSection {
    Custom(&'static str),
    Advanced,
    Timing,
}

impl ParameterSection {
    #[must_use]
    pub const fn name(self) -> TranslationKey {
        TranslationKey::new(match self {
            Self::Custom(key) => key,
            Self::Advanced => "parameter-section-advanced",
            Self::Timing => "parameter-section-timing",
        })
    }
}

/// Both representations come from the same typed runtime default.
#[derive(Clone, Copy, Debug)]
pub struct ParameterDefaultValue {
    pub summary: fn(&SummaryFormatter<'_>) -> Option<String>,
    pub literal: fn() -> serde_json::Value,
}

#[derive(Debug)]
pub struct Parameter {
    pub id: &'static str,
    pub name: TranslationKey,
    pub description: TranslationKey,
    pub kind: ParameterKind,
    /// Ungrouped parameters stay visible above the collapsible sections.
    pub section: Option<ParameterSection>,
    /// Stored as a static value or a script expression.
    pub scriptable: bool,
    /// The literal value can be unset, independently of script mode.
    pub optional: bool,
    /// The concrete value used by execution when the literal is unset.
    pub default_value: Option<ParameterDefaultValue>,
    pub platforms: Platforms,
}

impl Parameter {
    /// The behavior of an optional parameter when its literal value is unset.
    #[must_use]
    pub const fn placeholder_key(&self) -> Option<TranslationKey> {
        if self.optional && self.default_value.is_none() {
            Some(TranslationKey::with_attribute(self.name.id, "placeholder"))
        } else {
            None
        }
    }

    #[must_use]
    pub fn placeholder(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        if let Some(default_value) = self.default_value {
            format.value("summary-default", (default_value.summary)(format)?)
        } else {
            format.resolve(self.placeholder_key()?)
        }
    }
}

pub trait ParameterStorage {
    /// The underlying value, without Scriptable, Option or Param wrappers.
    type Literal;
    type Settings;
    const SCRIPTABLE: bool = false;
    const OPTIONAL: bool = false;
    const DEFAULT_SETTINGS: Self::Settings;
    const KIND: ParameterKind;
}

impl<T: ParameterStorage> ParameterStorage for Scriptable<T> {
    type Literal = T::Literal;
    const SCRIPTABLE: bool = true;
    const OPTIONAL: bool = T::OPTIONAL;
    type Settings = T::Settings;
    const DEFAULT_SETTINGS: Self::Settings = T::DEFAULT_SETTINGS;
    const KIND: ParameterKind = T::KIND;
}

impl<T: ParameterStorage> ParameterStorage for Option<T> {
    type Literal = T::Literal;
    const SCRIPTABLE: bool = T::SCRIPTABLE;
    const OPTIONAL: bool = true;
    type Settings = T::Settings;
    const DEFAULT_SETTINGS: Self::Settings = T::DEFAULT_SETTINGS;
    const KIND: ParameterKind = T::KIND;
}

pub trait ParamName {
    const NAME: &'static str;
}

pub trait ParamSpec: ParamName {
    const KIND: ParameterKind;
}

#[derive(Deserialize, Serialize)]
#[serde(transparent)]
pub struct Param<T, N> {
    value: T,
    #[serde(skip)]
    name: PhantomData<N>,
}

impl<T, N> Param<T, N> {
    pub const fn new(value: T) -> Self {
        Self {
            value,
            name: PhantomData,
        }
    }

    pub const fn value(&self) -> &T {
        &self.value
    }

    pub fn into_value(self) -> T {
        self.value
    }
}

impl<T, N: ParamName> Param<T, N> {
    pub const fn name(&self) -> &'static str {
        N::NAME
    }
}

impl<T: Copy, N> Copy for Param<T, N> {}

impl<T: Clone, N> Clone for Param<T, N> {
    fn clone(&self) -> Self {
        Self::new(self.value.clone())
    }
}

impl<T: fmt::Debug, N> fmt::Debug for Param<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value.fmt(f)
    }
}

impl<T: Default, N> Default for Param<T, N> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T, N> Deref for Param<T, N> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl<T, N> From<T> for Param<T, N> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: ParameterStorage, N> ParameterStorage for Param<T, N> {
    type Literal = T::Literal;
    const SCRIPTABLE: bool = T::SCRIPTABLE;
    const OPTIONAL: bool = T::OPTIONAL;
    type Settings = T::Settings;
    const DEFAULT_SETTINGS: Self::Settings = T::DEFAULT_SETTINGS;
    const KIND: ParameterKind = T::KIND;
}

impl<T: ParameterSummary, N> ParameterSummary for Param<T, N> {
    fn parameter_summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.value.parameter_summary(format)
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::{Click, MessageBox, RandomString};
    #[test]
    fn metadata_preserves_storage_wrappers() {
        for (def, key, scriptable, optional) in [
            (&Click::DEFINITION, "amount", true, true),
            (&Click::DEFINITION, "button", true, false),
            (&Click::DEFINITION, "timeout", false, true),
            (&MessageBox::DEFINITION, "buttons", false, false),
            (&RandomString::DEFINITION, "result", false, false),
        ] {
            let field = def.parameters.iter().find(|field| field.id == key).unwrap();
            assert_eq!(
                (field.scriptable, field.optional),
                (scriptable, optional),
                "{key}"
            );
        }
    }
}
