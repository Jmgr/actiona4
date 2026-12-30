use extension::protocols::pixels::RgbaPixels;
pub use extension::protocols::ui::ShowContent;
use rquickjs::{Ctx, Result, Value, prelude::Rest};

use super::{console::js::JsConsole, image::js::JsImage};

pub mod js;
mod message;
pub use message::{message_body, message_text};

/// Take the snapshot in the script context, before waiting for a window.
pub fn snapshot<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> Result<ShowContent> {
    if let Some(image) = image_pixels(&value)? {
        return Ok(ShowContent::Image(image));
    }
    let text = if let Some(string) = value.as_string() {
        string.to_string()?
    } else {
        JsConsole::args_to_pretty_string(ctx, Rest(vec![value]))
    };
    Ok(ShowContent::Text(text))
}

fn image_pixels(value: &Value<'_>) -> Result<Option<RgbaPixels>> {
    let Some(image) = value
        .as_object()
        .and_then(|object| object.as_class::<JsImage>())
    else {
        return Ok(None);
    };
    Ok(Some(image.try_borrow()?.to_inner().as_rgba8().into()))
}

#[cfg(test)]
mod tests {
    use rquickjs::{Context, Runtime};

    use super::{ShowContent, snapshot};
    use crate::runtime::Runtime as ScriptRuntime;

    #[test]
    fn unavailable_ui_rejects_the_task() {
        ScriptRuntime::test_with_script_engine(async |engine| {
            for call in ["ui.show('hello')", "dialogs.messageBox('hello')"] {
                let script = format!("await {call}.catch((error) => String(error))");
                let error = engine.eval_async::<String>(&script).await.unwrap();
                assert!(error.contains("UI extension is not available"), "{error}");
            }
        });
    }

    #[test]
    fn formats_values_without_quoting_top_level_strings() {
        let runtime = Runtime::new().unwrap();
        Context::full(&runtime).unwrap().with(|ctx| {
            let text = |source: &str| {
                let ShowContent::Text(text) = snapshot(&ctx, ctx.eval(source).unwrap()).unwrap()
                else {
                    panic!("expected text")
                };
                text
            };
            assert_eq!(text("'  a\\nb'"), "  a\nb");
            assert_eq!(text("false"), "false");
            assert_eq!(text("0"), "0");
            assert_eq!(text("null"), "null");
            assert_eq!(text("undefined"), "undefined");
            assert_eq!(text("({ toString() { return 'custom' } })"), "custom");
            assert_eq!(
                text("({ items: [1, 2] })"),
                "{\n  items: [\n    1,\n    2\n  ]\n}"
            );
            assert!(text("let a = []; a.push(a); a").contains("[Circular]"));
        });
    }

    #[test]
    fn snapshot_preserves_image_pixels_after_mutation() {
        ScriptRuntime::test_with_script_engine(async |engine| {
            let content = engine
                .eval_async_with(
                    "const image = new Image(3, 2); image.fill(Color.Red); image",
                    |ctx, value| snapshot(&ctx, value),
                )
                .await
                .unwrap();
            engine
                .eval_async::<()>("image.fill(Color.Blue)")
                .await
                .unwrap();
            let ShowContent::Image(pixels) = content else {
                panic!("expected image")
            };
            assert_eq!(pixels.dimensions(), (3, 2));
            assert_eq!(pixels.get_pixel(0, 0).0, [255, 0, 0, 255]);
        });
    }
}
