#![allow(clippy::needless_pass_by_value)]

use macros::{FromJsObject, js_class, js_methods, options};
use rquickjs::{Ctx, JsLifetime, Promise, Result, Value, class::Trace, prelude::Opt};

use crate::{
    IntoJsResult,
    api::{
        dialogs,
        dialogs::js::JsMessageBoxResult,
        js::{
            abort_controller::JsAbortSignal, classes::SingletonClass, duration::JsDuration,
            task::task_with_token,
        },
    },
    runtime::WithUserData,
};

/// Options for a viewer window.
/// @category UI
#[options]
#[derive(Clone, Debug, FromJsObject)]
pub struct JsUiShowOptions {
    /// Window title. Defaults to Actiona.
    pub title: Option<String>,
    /// Close after this duration and return `MessageBoxResult.Timeout`.
    pub timeout: Option<JsDuration>,
    /// Abort the task and close its window.
    pub signal: Option<JsAbortSignal>,
}

/// Display script values in independent windows.
/// @category UI
/// @singleton
#[derive(Debug, Default, JsLifetime, Trace)]
#[js_class]
pub struct JsUi {}

impl SingletonClass<'_> for JsUi {}

#[js_methods]
impl JsUi {
    /// Show an Image in a zoomable viewer or another value as selectable text.
    /// OK, Enter, Escape and closing the window return `MessageBoxResult.Ok`.
    /// Cancelling the task closes its window and rejects the task.
    /// ```ts
    /// await ui.show(vars.image, { title: "Generated image" });
    /// await ui.show({ name: "Paris", population: 2100000 });
    /// ```
    /// @param value: unknown
    /// @param options?: UiShowOptions
    /// @returns Task<MessageBoxResult>
    pub fn show<'js>(
        &self,
        ctx: Ctx<'js>,
        value: Value<'js>,
        options: Opt<JsUiShowOptions>,
    ) -> Result<Promise<'js>> {
        let options = options.0.unwrap_or_default();
        let content = super::snapshot(&ctx, value)?;
        task_with_token(ctx, options.signal, async move |ctx, token| {
            let ui = ctx.user_data().ui_extension().into_js_result(&ctx)?;
            let show = ui.show(content, options.title);
            let answer = dialogs::show(&token, options.timeout.map(Into::into), show)
                .await
                .into_js_result(&ctx)?;
            Ok(answer.map_or(JsMessageBoxResult::Timeout, |()| JsMessageBoxResult::Ok))
        })
    }
}
