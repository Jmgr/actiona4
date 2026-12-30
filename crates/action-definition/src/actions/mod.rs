use std::ops::{Deref, DerefMut};

use icons::common::IconType;
use macros::{ActionDefinitions, common_parameters};
use serde::{Deserialize, Serialize};
use strum::{EnumIter, IntoStaticStr};
use types::platform::Platforms;

use crate::{
    TranslationKey,
    parameters::{Param, Parameter, ParameterKind, ParameterSection, duration::DurationValue},
    scriptable::Scriptable,
    tree::BranchKind,
};

pub mod ai;
pub mod clipboard;
pub mod flow;
pub mod misc;
pub mod mouse;
pub mod random;
pub(crate) mod summary;
pub mod system;
pub mod ui;

pub use ai::*;
pub use clipboard::*;
pub use flow::*;
pub use macros::action;
pub use misc::*;
pub use mouse::*;
pub use random::*;
pub use summary::SummaryFormatter;
pub use system::*;
pub use ui::*;

#[common_parameters]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CommonParameters {
    #[parameter(section = Timing, translation = "action-timeout")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<DurationValue>,

    #[parameter(section = Timing, translation = "action-pause-before")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_before: Option<DurationValue>,

    #[parameter(section = Timing, translation = "action-pause-after")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_after: Option<DurationValue>,
}

impl CommonParameters {
    /// Nested inputs share the stored timeout field but have no handler of their own.
    pub const INPUT_TIMEOUT_PARAMETER: Parameter = Parameter {
        section: Some(ParameterSection::Advanced),
        description: TranslationKey::with_attribute("action-timeout", "input-description"),
        ..Self::TIMEOUT_PARAMETER
    };

    pub const GROUP_TIMEOUT_PARAMETER: Parameter = Parameter {
        name: TranslationKey::with_attribute("action-group-timeout", "name"),
        description: TranslationKey::with_attribute("action-group-timeout", "description"),
        ..Self::TIMEOUT_PARAMETER
    };

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.timeout.is_none() && self.pause_before.is_none() && self.pause_after.is_none()
    }
}

#[static_dispatch::setup]
pub trait WithDefinition {
    fn definition(&self) -> &'static ActionDefinition;
}

#[static_dispatch::setup]
pub trait WithCommonParameters {
    fn timeout(&self) -> &Option<DurationValue>;
    fn pause_before(&self) -> &Option<DurationValue>;
    fn pause_after(&self) -> &Option<DurationValue>;

    fn set_timeout(&mut self, timeout: Option<DurationValue>);
    fn set_pause_before(&mut self, pause_before: Option<DurationValue>);
    fn set_pause_after(&mut self, pause_after: Option<DurationValue>);
}

#[static_dispatch::setup]
pub trait ActionBranches {
    fn has_input_timeout(&self) -> bool {
        false
    }

    fn action_branches(&self) -> Vec<BranchKind> {
        Vec::new()
    }
}

/// Formats the selected parameters shown beside an action.
#[static_dispatch::setup]
pub trait ActionSummary {
    #[must_use]
    fn summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        None
    }
}

/// Lets an action hide/disable some of its own parameters depending on the
/// current value of another parameter (e.g. a "mode" enum that only makes
/// `start`/`end` relevant in one mode and `time` in another).
#[static_dispatch::setup]
pub trait ParameterAvailability {
    /// Ids (matching [`Parameter::id`]) of parameters that are currently
    /// disabled given the action's other parameter values. Empty means every
    /// parameter is available.
    fn disabled_parameters(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Ids of the parameters that `disabled_parameters` reads. A reactive UI
    /// can use this to scope its recompute (e.g. a memo) to just these
    /// parameters instead of the action's full parameter set. Empty means
    /// `disabled_parameters` never returns anything but the default.
    fn watched_parameters(&self) -> Vec<&'static str> {
        Vec::new()
    }
}

pub trait Branching: ActionBranches + WithDefinition + WithCommonParameters {
    fn branches(&self) -> Vec<BranchKind> {
        let mut branches = self.action_branches();

        if self.definition().supports_timeout
            && (self.timeout().is_some() || self.has_input_timeout())
        {
            branches.push(BranchKind::Timeout);
        }

        branches
    }
}

impl<T> Branching for T where T: ActionBranches + WithDefinition + WithCommonParameters {}

/// Pairs an action instance with the [`CommonParameters`] every action carries.
/// Each [`ActionInstance`] variant holds `WithCommon<T>`, so common parameters
/// live in one place rather than being injected into every action struct. The
/// blanket impls below forward the common-parameter traits to the wrapper and
/// the action-specific traits to the inner action, and `Deref` forwards field
/// access, so `WithCommon<Click>` behaves like a `Click` that also has common
/// parameters.
#[derive(Clone, Debug, Default)]
pub struct WithCommon<T> {
    pub common: CommonParameters,

    pub action: T,
}

impl<T: Serialize> Serialize for WithCommon<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        if serializer.is_human_readable() {
            #[derive(Serialize)]
            struct HumanReadable<'a, T> {
                #[serde(flatten, skip_serializing_if = "CommonParameters::is_empty")]
                common: &'a CommonParameters,

                #[serde(flatten)]
                action: &'a T,
            }

            HumanReadable {
                common: &self.common,
                action: &self.action,
            }
            .serialize(serializer)
        } else {
            (
                (
                    &self.common.timeout,
                    &self.common.pause_before,
                    &self.common.pause_after,
                ),
                &self.action,
            )
                .serialize(serializer)
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for WithCommon<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        if deserializer.is_human_readable() {
            #[derive(Deserialize)]
            struct HumanReadable<T> {
                #[serde(flatten, default)]
                common: CommonParameters,

                #[serde(flatten)]
                action: T,
            }

            let HumanReadable { common, action } = HumanReadable::deserialize(deserializer)?;
            Ok(Self { common, action })
        } else {
            let ((timeout, pause_before, pause_after), action) =
                Deserialize::deserialize(deserializer)?;
            Ok(Self {
                common: CommonParameters {
                    timeout,
                    pause_before,
                    pause_after,
                },
                action,
            })
        }
    }
}

impl<T> WithCommon<T> {
    pub fn new(action: T) -> Self {
        Self {
            common: CommonParameters::default(),
            action,
        }
    }
}

impl<T> From<T> for WithCommon<T> {
    fn from(action: T) -> Self {
        Self::new(action)
    }
}

impl<T> Deref for WithCommon<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.action
    }
}

impl<T> DerefMut for WithCommon<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.action
    }
}

impl<T: WithDefinition> WithDefinition for WithCommon<T> {
    fn definition(&self) -> &'static ActionDefinition {
        self.action.definition()
    }
}

impl<T> WithCommonParameters for WithCommon<T> {
    fn timeout(&self) -> &Option<DurationValue> {
        &self.common.timeout
    }

    fn pause_before(&self) -> &Option<DurationValue> {
        &self.common.pause_before
    }

    fn pause_after(&self) -> &Option<DurationValue> {
        &self.common.pause_after
    }

    fn set_timeout(&mut self, timeout: Option<DurationValue>) {
        self.common.timeout = timeout.into();
    }

    fn set_pause_before(&mut self, pause_before: Option<DurationValue>) {
        self.common.pause_before = pause_before.into();
    }

    fn set_pause_after(&mut self, pause_after: Option<DurationValue>) {
        self.common.pause_after = pause_after.into();
    }
}

impl<T: ActionBranches> ActionBranches for WithCommon<T> {
    fn has_input_timeout(&self) -> bool {
        self.action.has_input_timeout()
    }

    fn action_branches(&self) -> Vec<BranchKind> {
        self.action.action_branches()
    }
}

impl<T: ParameterAvailability> ParameterAvailability for WithCommon<T> {
    fn disabled_parameters(&self) -> Vec<&'static str> {
        self.action.disabled_parameters()
    }

    fn watched_parameters(&self) -> Vec<&'static str> {
        self.action.watched_parameters()
    }
}

impl<T: ActionSummary> ActionSummary for WithCommon<T> {
    fn summary(&self, format: &SummaryFormatter<'_>) -> Option<String> {
        self.action.summary(format)
    }
}

#[derive(ActionDefinitions, Clone, Debug)]
#[static_dispatch::setup]
pub enum ActionInstance {
    // Clipboard
    ClearClipboard(WithCommon<ClearClipboard>),
    GetClipboardText(WithCommon<GetClipboardText>),
    SetClipboardText(WithCommon<SetClipboardText>),
    WaitForClipboardChanged(WithCommon<WaitForClipboardChanged>),

    // Flow
    And(WithCommon<And>),
    Break(WithCommon<Break>),
    Continue(WithCommon<Continue>),
    Exit(WithCommon<Exit>),
    Goto(WithCommon<Goto>),
    If(WithCommon<If>),
    For(WithCommon<For>),
    ForEach(WithCommon<ForEach>),
    Marker(WithCommon<Marker>),
    Loop(WithCommon<Loop>),
    Or(WithCommon<Or>),
    Stop(WithCommon<Stop>),
    Switch(WithCommon<Switch>),
    Test(WithCommon<Test>),
    Wait(WithCommon<Wait>),
    WaitUntil(WithCommon<WaitUntil>),
    WaitWhile(WithCommon<WaitWhile>),
    While(WithCommon<While>),

    // UI
    MessageBox(WithCommon<MessageBox>),
    Show(WithCommon<Show>),

    // Random
    RandomBranch(WithCommon<RandomBranch>),
    RandomItem(WithCommon<RandomItem>),
    RandomInteger(WithCommon<RandomInteger>),
    RandomNumber(WithCommon<RandomNumber>),
    RandomString(WithCommon<RandomString>),

    // Mouse
    ButtonCondition(WithCommon<ButtonCondition>),
    Click(WithCommon<Click>),
    DoubleClick(WithCommon<DoubleClick>),
    GetCursorPosition(WithCommon<GetCursorPosition>),
    MoveCursor(WithCommon<MoveCursor>),
    Press(WithCommon<Press>),
    Release(WithCommon<Release>),
    Scroll(WithCommon<Scroll>),
    SetCursorPosition(WithCommon<SetCursorPosition>),
    WaitForButton(WithCommon<WaitForButton>),
    WaitForMovement(WithCommon<WaitForMovement>),
    WaitForScroll(WithCommon<WaitForScroll>),

    // System
    Code(WithCommon<Code>),
    Open(WithCommon<Open>),

    // AI
    GenerateText(WithCommon<GenerateText>),
    GenerateNumber(WithCommon<GenerateNumber>),
    GenerateJson(WithCommon<GenerateJson>),
    GenerateImage(WithCommon<GenerateImage>),
}

static_dispatch::implementation!(WithDefinition for ActionInstance);
static_dispatch::implementation!(WithCommonParameters for ActionInstance);
static_dispatch::implementation!(ActionBranches for ActionInstance);
static_dispatch::implementation!(ActionSummary for ActionInstance);
static_dispatch::implementation!(ParameterAvailability for ActionInstance);

#[derive(Clone, Copy, Debug)]
pub enum ActionEffect {
    ReadState,
    ChangeState,
    TransformData,
    ControlFlow,
    ExternalSystem,
    Destructive,
}

#[derive(Clone, Copy, Debug, EnumIter, Eq, IntoStaticStr, Ord, PartialEq, PartialOrd)]
#[strum(serialize_all = "kebab-case")]
#[repr(u8)]
pub enum ActionCategory {
    Mouse,
    Keyboard,
    Window,
    FileSystem,
    Data,
    Flow,
    Random,
    System,
    Clipboard,
    Ai,
    Ui,
}

impl ActionCategory {
    #[must_use]
    pub const fn icon(&self) -> IconType {
        match self {
            Self::Mouse => IconType::Mouse,
            Self::Keyboard => IconType::Keyboard,
            Self::Window => IconType::AppWindow,
            Self::FileSystem => IconType::Folder,
            Self::Data => IconType::Database,
            Self::Flow => IconType::Workflow,
            Self::Random => IconType::Dices,
            Self::System => IconType::Settings,
            Self::Clipboard => IconType::Clipboard,
            Self::Ai => IconType::BrainCircuit,
            Self::Ui => IconType::PanelsTopLeft,
        }
    }

    #[must_use]
    pub fn name(self) -> TranslationKey {
        TranslationKey::with_attribute("action-category", self.into())
    }
}

#[derive(Debug)]
pub struct ActionDefinition {
    pub id: &'static str,
    pub name: TranslationKey,
    pub description: TranslationKey,
    pub icon: IconType,
    pub parameters: &'static [Parameter],
    pub create_instance: fn() -> ActionInstance,
    pub effect: ActionEffect,
    pub category: ActionCategory,
    pub supports_timeout: bool,
    pub is_waitable: bool,
    pub is_looping: bool,
    pub platforms: Platforms,
}
