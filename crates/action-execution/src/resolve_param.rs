pub use action_definition::parameters::validation::ValidationError;
use action_definition::{
    parameters::{
        Param, ParamSpec, ParameterKind, duration::DurationValue, label::Label,
        source_code::SourceCode, variable::Variable,
    },
    scriptable::Scriptable,
};
use actiona_core::{
    api::{
        action_result::{ActionResult, js::JsActionResult},
        js::duration::JsDuration,
        point::{Point, js::JsPoint},
    },
    scripting::ScriptError,
};
use rquickjs::{Coerced, FromJs};

use crate::ExecutionContext;

#[derive(Debug, thiserror::Error)]
enum ResolveParamErrorMessage {
    #[error("{0}")]
    Script(String),
    #[error(transparent)]
    Validation(#[from] ValidationError),
}

#[derive(Debug, thiserror::Error)]
#[error("failed to resolve parameter `{parameter}`: {message}")]
pub struct ResolveParamError {
    parameter: &'static str,
    message: ResolveParamErrorMessage,
    cancelled: bool,
    line: Option<u32>,
    column: Option<u32>,
}

impl ResolveParamError {
    #[must_use]
    pub fn new(parameter: &'static str, script_error: &ScriptError) -> Self {
        Self {
            parameter,
            message: ResolveParamErrorMessage::Script(script_error.to_string()),
            cancelled: script_error.is_cancelled(),
            line: script_error.line(),
            column: script_error.column(),
        }
    }

    #[must_use]
    pub const fn validation(parameter: &'static str, error: ValidationError) -> Self {
        Self {
            parameter,
            message: ResolveParamErrorMessage::Validation(error),
            cancelled: false,
            line: None,
            column: None,
        }
    }

    #[must_use]
    pub(crate) const fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    #[must_use]
    pub const fn parameter(&self) -> &'static str {
        self.parameter
    }

    /// The validation error, if this failure came from parameter validation
    /// rather than script evaluation. A future localization layer can match
    /// on its variant instead of parsing [`Self::error`]'s text.
    #[must_use]
    pub const fn validation_error(&self) -> Option<&ValidationError> {
        match &self.message {
            ResolveParamErrorMessage::Validation(error) => Some(error),
            ResolveParamErrorMessage::Script(_) => None,
        }
    }

    #[must_use]
    pub fn error(&self) -> String {
        self.message.to_string()
    }

    #[must_use]
    pub const fn line(&self) -> Option<u32> {
        self.line
    }

    #[must_use]
    pub const fn column(&self) -> Option<u32> {
        self.column
    }
}

/// Resolves a named action parameter against an execution context.
#[allow(async_fn_in_trait)]
pub trait ResolveParam<T> {
    async fn resolve(&self, context: &ExecutionContext) -> Result<T, ResolveParamError>;
}

/// Resolves a parameter storage value when the parameter name is supplied by
/// the typed [`Param`] wrapper.
#[allow(async_fn_in_trait)]
pub trait ResolveParamValue<T> {
    async fn resolve_value(
        &self,
        parameter: &'static str,
        context: &ExecutionContext,
    ) -> Result<T, ResolveParamError>;
}

impl<T, N, R> ResolveParam<R> for Param<T, N>
where
    T: ResolveParamValue<R>,
    N: ParamSpec,
    R: ValidateParamValue,
{
    async fn resolve(&self, context: &ExecutionContext) -> Result<R, ResolveParamError> {
        let value = self.value().resolve_value(self.name(), context).await?;
        value
            .validate_param(&N::KIND)
            .map_err(|err| ResolveParamError::validation(self.name(), err))?;
        Ok(value)
    }
}

pub trait ValidateParamValue {
    fn validate_param(&self, kind: &ParameterKind) -> Result<(), ValidationError>;
}

impl ValidateParamValue for () {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl ValidateParamValue for ActionResult {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl ValidateParamValue for String {
    fn validate_param(&self, kind: &ParameterKind) -> Result<(), ValidationError> {
        kind.validate_text(self)
    }
}

impl ValidateParamValue for Point {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl ValidateParamValue for bool {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl ValidateParamValue for DurationValue {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl ValidateParamValue for i64 {
    fn validate_param(&self, kind: &ParameterKind) -> Result<(), ValidationError> {
        kind.validate_integer(*self)
    }
}

impl ValidateParamValue for f64 {
    fn validate_param(&self, kind: &ParameterKind) -> Result<(), ValidationError> {
        kind.validate_decimal(*self)
    }
}

impl ValidateParamValue for u32 {
    fn validate_param(&self, kind: &ParameterKind) -> Result<(), ValidationError> {
        kind.validate_unsigned_integer(*self)
    }
}

impl<T> ValidateParamValue for Option<T>
where
    T: ValidateParamValue,
{
    fn validate_param(&self, kind: &ParameterKind) -> Result<(), ValidationError> {
        match self {
            Some(value) => value.validate_param(kind),
            None => Ok(()),
        }
    }
}

impl ValidateParamValue for Label {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        Ok(())
    }
}

impl ValidateParamValue for Variable {
    fn validate_param(&self, _kind: &ParameterKind) -> Result<(), ValidationError> {
        // TODO: validate
        Ok(())
    }
}

impl ResolveParamValue<Self> for Variable {
    async fn resolve_value(
        &self,
        _parameter: &'static str,
        _context: &ExecutionContext,
    ) -> Result<Self, ResolveParamError> {
        Ok(self.clone())
    }
}

pub trait ScriptableParamValue: Clone {
    type ScriptValue: for<'js> FromJs<'js> + Send + 'static;

    fn from_script_value(value: Self::ScriptValue) -> Self;
}

impl<T> ResolveParamValue<T> for Scriptable<T>
where
    T: ScriptableParamValue,
{
    async fn resolve_value(
        &self,
        parameter: &'static str,
        context: &ExecutionContext,
    ) -> Result<T, ResolveParamError> {
        match self {
            Self::Static { value } => Ok(value.clone()),
            Self::Script { source } => {
                let value = context
                    .script_engine
                    .eval_async::<T::ScriptValue>(source)
                    .await
                    .map_err(|err| ResolveParamError::new(parameter, &err))?;
                Ok(T::from_script_value(value))
            }
        }
    }
}

impl ScriptableParamValue for String {
    type ScriptValue = Coerced<Self>;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        value.0
    }
}

impl ScriptableParamValue for Point {
    type ScriptValue = JsPoint;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        value.into()
    }
}

impl ScriptableParamValue for i64 {
    type ScriptValue = Self;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        value
    }
}

impl ScriptableParamValue for f64 {
    type ScriptValue = Self;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        value
    }
}

impl ScriptableParamValue for u32 {
    type ScriptValue = Self;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        value
    }
}

impl ScriptableParamValue for bool {
    type ScriptValue = Self;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        value
    }
}

impl ScriptableParamValue for DurationValue {
    type ScriptValue = JsDuration;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        Self::new(value.into())
    }
}

impl ScriptableParamValue for Label {
    type ScriptValue = String;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        Self::new(value)
    }
}

impl ScriptableParamValue for Variable {
    type ScriptValue = String;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        Self::new(value)
    }
}

impl<T> ScriptableParamValue for Option<T>
where
    T: ScriptableParamValue,
{
    type ScriptValue = Option<T::ScriptValue>;

    fn from_script_value(value: Self::ScriptValue) -> Self {
        value.map(T::from_script_value)
    }
}

impl ResolveParamValue<bool> for SourceCode {
    async fn resolve_value(
        &self,
        parameter: &'static str,
        context: &ExecutionContext,
    ) -> Result<bool, ResolveParamError> {
        context
            .script_engine
            .eval_async::<bool>(self.inner())
            .await
            .map_err(|err| ResolveParamError::new(parameter, &err))
    }
}

impl ResolveParamValue<()> for SourceCode {
    async fn resolve_value(
        &self,
        parameter: &'static str,
        context: &ExecutionContext,
    ) -> Result<(), ResolveParamError> {
        context
            .script_engine
            .eval_async::<()>(self.inner())
            .await
            .map_err(|err| ResolveParamError::new(parameter, &err))?;
        Ok(())
    }
}

impl ResolveParamValue<Option<ActionResult>> for SourceCode {
    async fn resolve_value(
        &self,
        parameter: &'static str,
        context: &ExecutionContext,
    ) -> Result<Option<ActionResult>, ResolveParamError> {
        let result = context
            .script_engine
            .eval_async::<Option<JsActionResult>>(self.inner())
            .await
            .map_err(|err| ResolveParamError::new(parameter, &err))?;
        Ok(result.map(JsActionResult::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use action_definition::{
        actions::{
            MessageBox,
            clipboard::{ClearClipboard, ClipboardMode},
            mouse::click::Click,
        },
        parameters::{Param, ParamName, ParamSpec, ParameterKind, text::TextParameter},
        scriptable::Scriptable,
    };
    use actiona_core::runtime::{
        ExtensionDiscovery, Runtime, RuntimeOptions, RuntimePlatformSetup,
    };
    use parking_lot::Mutex;
    use tokio_util::sync::CancellationToken;

    use super::ResolveParam;
    use crate::{ExecutionContext, ResolveParamError};

    struct TitleParam;

    impl ParamName for TitleParam {
        const NAME: &'static str = "title";
    }

    impl ParamSpec for TitleParam {
        const KIND: ParameterKind = ParameterKind::Text(TextParameter {
            max_length: Some(5),
            picker: None,
        });
    }

    async fn resolve_click_amount(source: &str) -> Result<Option<i64>, ResolveParamError> {
        let result = Arc::new(Mutex::new(None));
        let output = result.clone();
        let source = source.to_owned();
        let platform =
            RuntimePlatformSetup::new(false).expect("RuntimePlatformSetup::new should succeed");

        Runtime::run(
            platform,
            move |runtime, script_engine| async move {
                let click = Click {
                    amount: Scriptable::new_script(source).into(),
                    ..Default::default()
                };
                let context =
                    ExecutionContext::new(CancellationToken::new(), runtime, script_engine);

                *output.lock() = Some(click.amount.resolve(&context).await);

                Ok(())
            },
            RuntimeOptions {
                install_ctrl_c_handler: false,
                show_tray_icon: false,
                discover_extensions: ExtensionDiscovery::None,
                ..Default::default()
            },
        )
        .await
        .expect("runtime should run parameter resolution test");

        result.lock().take().expect("test should resolve parameter")
    }

    async fn resolve_title(source: &str) -> Result<String, ResolveParamError> {
        let result = Arc::new(Mutex::new(None));
        let output = result.clone();
        let source = source.to_owned();
        let platform =
            RuntimePlatformSetup::new(false).expect("RuntimePlatformSetup::new should succeed");

        Runtime::run(
            platform,
            move |runtime, script_engine| async move {
                let title: Param<Scriptable<String>, TitleParam> =
                    Scriptable::new_script(source).into();
                let context =
                    ExecutionContext::new(CancellationToken::new(), runtime, script_engine);

                *output.lock() = Some(title.resolve(&context).await);

                Ok(())
            },
            RuntimeOptions {
                install_ctrl_c_handler: false,
                show_tray_icon: false,
                discover_extensions: ExtensionDiscovery::None,
                ..Default::default()
            },
        )
        .await
        .expect("runtime should run parameter resolution test");

        result.lock().take().expect("test should resolve parameter")
    }

    #[tokio::test]
    async fn resolves_static_and_scripted_clipboard_modes() {
        let platform =
            RuntimePlatformSetup::new(false).expect("RuntimePlatformSetup::new should succeed");

        Runtime::run(
            platform,
            |runtime, script_engine| async move {
                let context =
                    ExecutionContext::new(CancellationToken::new(), runtime, script_engine);
                let mut action = ClearClipboard::default();
                assert_eq!(
                    action.mode.resolve(&context).await?,
                    ClipboardMode::Clipboard,
                );

                action.mode = Scriptable::new_static(ClipboardMode::Selection).into();
                assert_eq!(
                    action.mode.resolve(&context).await?,
                    ClipboardMode::Selection
                );

                action.mode = Scriptable::new_script("ClipboardMode.Clipboard").into();
                assert_eq!(
                    action.mode.resolve(&context).await?,
                    ClipboardMode::Clipboard,
                );
                Ok(())
            },
            RuntimeOptions {
                install_ctrl_c_handler: false,
                show_tray_icon: false,
                discover_extensions: ExtensionDiscovery::None,
                ..Default::default()
            },
        )
        .await
        .expect("runtime should resolve clipboard modes");
    }

    #[tokio::test]
    async fn resolve_allows_zero_click_amount() {
        let amount = resolve_click_amount("0").await.unwrap();

        assert_eq!(amount, Some(0));
    }

    #[tokio::test]
    async fn resolve_rejects_click_amount_below_min() {
        let error = resolve_click_amount("-1").await.unwrap_err();

        assert_eq!(error.parameter(), "amount");
        assert_eq!(error.error(), "must be at least 0");
        assert_eq!(error.line(), None);
        assert_eq!(error.column(), None);
    }

    #[tokio::test]
    async fn resolve_rejects_click_amount_above_max() {
        let error = resolve_click_amount("2147483648").await.unwrap_err();

        assert_eq!(error.parameter(), "amount");
        assert_eq!(error.error(), "must be at most 2147483647");
        assert_eq!(error.line(), None);
        assert_eq!(error.column(), None);
    }

    #[tokio::test]
    async fn scripted_text_uses_javascript_string_conversion() {
        Runtime::run(
            RuntimePlatformSetup::new(false).unwrap(),
            |runtime, script_engine| async move {
                let context =
                    ExecutionContext::new(CancellationToken::new(), runtime, script_engine);
                let mut message = MessageBox::default();
                for (source, expected) in [
                    ("true", "true"),
                    ("1e-7", "1e-7"),
                    ("[1, 2, 3]", "1,2,3"),
                    ("({})", "[object Object]"),
                    ("null", "null"),
                    ("undefined", "undefined"),
                    ("({ toString() { return 'custom'; } })", "custom"),
                    ("new Point(1, 2)", "Point(x: 1, y: 2)"),
                ] {
                    message.text = Scriptable::new_script(source).into();
                    assert_eq!(message.text.resolve(&context).await?, expected, "{source}");
                }

                // Optional text fields still treat null and undefined as absent.
                for source in ["null", "undefined"] {
                    message.title = Scriptable::new_script(source).into();
                    assert_eq!(message.title.resolve(&context).await?, None);
                }
                message.title = Scriptable::new_script("false").into();
                assert_eq!(
                    message.title.resolve(&context).await?.as_deref(),
                    Some("false")
                );

                message.text = Scriptable::new_script(
                    "({ toString() { throw new Error('conversion failed'); } })",
                )
                .into();
                let error = message.text.resolve(&context).await.unwrap_err();
                assert_eq!(error.parameter(), "text");
                assert!(error.error().contains("conversion failed"), "{error}");
                Ok(())
            },
            RuntimeOptions {
                install_ctrl_c_handler: false,
                show_tray_icon: false,
                discover_extensions: ExtensionDiscovery::None,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn scripted_text_validates_length_after_conversion() {
        let error = resolve_title("123456").await.unwrap_err();
        assert_eq!(error.error(), "must be at most 5 characters");
    }

    #[tokio::test]
    async fn resolve_allows_text_at_max_length() {
        let title = resolve_title("'hello'").await.unwrap();

        assert_eq!(title, "hello");
    }

    #[tokio::test]
    async fn resolve_counts_text_max_length_in_graphemes() {
        let title = resolve_title("'a\\u0302👍🏽🇬🇧'").await.unwrap();

        assert_eq!(title, "a\u{0302}👍🏽🇬🇧");
    }

    #[tokio::test]
    async fn resolve_rejects_text_above_max_length() {
        let error = resolve_title("'hellos'").await.unwrap_err();

        assert_eq!(error.parameter(), "title");
        assert_eq!(error.error(), "must be at most 5 characters");
        assert_eq!(error.line(), None);
        assert_eq!(error.column(), None);
    }

    #[test]
    fn validate_rejects_non_finite_decimal() {
        use action_definition::parameters::{ParameterKind, decimal::DecimalParameter};

        use super::{ValidateParamValue, ValidationError};

        let kind = ParameterKind::Decimal(DecimalParameter {
            min: Some(0.0),
            max: None,
        });

        assert!(matches!(
            f64::NAN.validate_param(&kind),
            Err(ValidationError::DecimalNotFinite)
        ));
        assert!(matches!(
            f64::INFINITY.validate_param(&kind),
            Err(ValidationError::DecimalNotFinite)
        ));
        assert!(matches!(
            f64::NEG_INFINITY.validate_param(&kind),
            Err(ValidationError::DecimalNotFinite)
        ));
        assert!(1.5_f64.validate_param(&kind).is_ok());
    }
}
