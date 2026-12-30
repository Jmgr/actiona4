use std::collections::{BTreeMap, BTreeSet};

use extension::protocols::ui::MessageBody;
use html5ever::tokenizer::{
    BufferQueue, StartTag, TagToken, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
    states::RawKind,
};
use markdown::{ParseOptions, mdast::Node};
use rquickjs::{Coerced, Ctx, Exception, Object, Result, Value};
use ui_types::MessageBoxFormat as ResolvedFormat;

use super::{JsImage, image_pixels};
use crate::{api::dialogs::MessageBoxFormat, scripting::is_valid_js_identifier};

/// Resolve only image identifiers, while the JavaScript context is still available.
pub fn message_body(
    value: &Value<'_>,
    format: MessageBoxFormat,
    images: BTreeMap<String, JsImage>,
) -> Result<MessageBody> {
    if let Some(pixels) = image_pixels(value)? {
        return Ok(MessageBody {
            format: ResolvedFormat::Html,
            source: r#"<img src="image">"#.into(),
            images: BTreeMap::from([("image".into(), pixels)]),
        });
    }
    if value.is_array() {
        return Err(Exception::throw_type(
            value.ctx(),
            "Expected text or an Image",
        ));
    }
    message_text(
        value.ctx(),
        value.get::<Coerced<String>>()?.0,
        format,
        images,
    )
}

pub fn message_text(
    ctx: &Ctx<'_>,
    mut source: String,
    format: MessageBoxFormat,
    mut supplied: BTreeMap<String, JsImage>,
) -> Result<MessageBody> {
    let mut images = BTreeMap::new();
    let mut sources = BTreeSet::new();
    let format = match format {
        MessageBoxFormat::PlainText => ResolvedFormat::PlainText,
        MessageBoxFormat::Automatic | MessageBoxFormat::Html => {
            let layout = scan_html(&source, &mut sources);
            // GPUI treats a top-level image as a separate paragraph. Group inline
            // fragments, but leave lists, headings and other blocks intact.
            if layout == HtmlLayout::Inline && !sources.is_empty() {
                source = format!("<span>{source}</span>");
            }
            if format == MessageBoxFormat::Automatic && layout == HtmlLayout::None {
                ResolvedFormat::PlainText
            } else {
                ResolvedFormat::Html
            }
        }
        MessageBoxFormat::Markdown => {
            markdown_images(&source, &mut sources);
            ResolvedFormat::Markdown
        }
    };
    for src in sources {
        let name = src.strip_prefix("vars.").unwrap_or(&src);
        if !is_valid_js_identifier(name) {
            return Err(Exception::throw_type(
                ctx,
                "Image sources must be variable names such as vars.image",
            ));
        }
        if images.contains_key(name) {
            continue;
        }
        let pixels = if let Some(image) = supplied.remove(name) {
            image.into_inner().into_rgba8().into()
        } else {
            let vars: Option<Object> = ctx.globals().get("vars")?;
            let value = match vars {
                Some(vars) => vars.get(name)?,
                None => Value::new_undefined(ctx.clone()),
            };
            image_pixels(&value)?.ok_or_else(|| {
                Exception::throw_type(ctx, &format!("Message Box expected an Image for '{name}'"))
            })?
        };
        images.insert(name.to_owned(), pixels);
    }
    Ok(MessageBody {
        format,
        source,
        images,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HtmlLayout {
    None,
    Inline,
    Block,
}

struct HtmlScan<'a> {
    images: &'a mut BTreeSet<String>,
    layout: HtmlLayout,
}

impl TokenSink for HtmlScan<'_> {
    type Handle = ();

    fn process_token(&mut self, token: Token, _: u64) -> TokenSinkResult<()> {
        let TagToken(tag) = token else {
            return TokenSinkResult::Continue;
        };
        if tag.kind != StartTag {
            return TokenSinkResult::Continue;
        }
        // Recognize formatting tags, leaving placeholders and generic types like
        // Vec<String> literal. Even a single block rules out an inline wrapper.
        match tag.name.as_ref() {
            "img" => {
                if let Some(src) = tag
                    .attrs
                    .iter()
                    .find(|attr| attr.name.local.as_ref() == "src")
                {
                    self.images.insert(src.value.to_string());
                }
            }
            "a" | "b" | "br" | "code" | "del" | "em" | "i" | "mark" | "s" | "span" | "strong"
            | "u" => {}
            "html" | "body" | "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
            | "blockquote" | "pre" | "ul" | "ol" | "li" | "table" | "thead" | "tbody" | "tr"
            | "th" | "td" => self.layout = HtmlLayout::Block,
            "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
            "style" => return TokenSinkResult::RawData(RawKind::Rawtext),
            "title" | "textarea" => return TokenSinkResult::RawData(RawKind::Rcdata),
            _ => return TokenSinkResult::Continue,
        }
        if self.layout == HtmlLayout::None {
            self.layout = HtmlLayout::Inline;
        }
        TokenSinkResult::Continue
    }
}

fn scan_html(source: &str, images: &mut BTreeSet<String>) -> HtmlLayout {
    if !source.contains('<') {
        return HtmlLayout::None;
    }
    let mut input = BufferQueue::default();
    input.push_back(source.into());
    let mut tokenizer = Tokenizer::new(
        HtmlScan {
            images,
            layout: HtmlLayout::None,
        },
        TokenizerOpts::default(),
    );
    let _ = tokenizer.feed(&mut input);
    tokenizer.end();
    tokenizer.sink.layout
}

fn markdown_images(source: &str, images: &mut BTreeSet<String>) {
    // Match the renderer, including references and embedded HTML. Ignore code examples.
    let Ok(root) = markdown::to_mdast(source, &ParseOptions::gfm()) else {
        return;
    };
    let mut nodes = vec![&root];
    let mut definitions = BTreeMap::new();
    let mut references = Vec::new();
    while let Some(node) = nodes.pop() {
        match node {
            Node::Image(image) => {
                images.insert(image.url.clone());
            }
            Node::Html(html) => {
                scan_html(&html.value, images);
            }
            Node::ImageReference(reference) => references.push(&reference.identifier),
            Node::Definition(definition) => {
                definitions.insert(&definition.identifier, &definition.url);
            }
            _ => {}
        }
        if let Some(children) = node.children() {
            nodes.extend(children);
        }
    }
    for id in references {
        if let Some(&url) = definitions.get(id) {
            images.insert(url.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Runtime;

    #[test]
    fn automatic_detects_html_but_leaves_ordinary_text_and_markdown_literal() {
        Runtime::test_with_script_engine(async |engine| {
            for (source, expected) in [
                ("Hello\n  world &amp; goodbye", ResolvedFormat::PlainText),
                ("2 < 3 && 4 > 1", ResolvedFormat::PlainText),
                ("Vec<String> <name>", ResolvedFormat::PlainText),
                ("**Preview** ![photo](missing)", ResolvedFormat::PlainText),
                ("<!-- <img src=missing> -->", ResolvedFormat::PlainText),
                ("First<BR/>second", ResolvedFormat::Html),
                ("Hello <strong>world</strong>", ResolvedFormat::Html),
                ("<p class='notice'>Title</p>", ResolvedFormat::Html),
            ] {
                let body = engine
                    .with(|ctx| {
                        message_text(
                            &ctx,
                            source.into(),
                            MessageBoxFormat::default(),
                            BTreeMap::new(),
                        )
                    })
                    .await
                    .unwrap();
                assert_eq!(body.format, expected, "{source}");
                assert_eq!(body.source, source);
            }
        });
    }

    #[test]
    fn block_markup_keeps_its_structure_and_raw_text_is_not_an_image() {
        let mut images = BTreeSet::new();
        assert_eq!(
            scan_html(
                r#"<h1>Title</h1><script>'<img src="unused">'</script><img src="photo">"#,
                &mut images,
            ),
            HtmlLayout::Block
        );
        assert_eq!(images, BTreeSet::from(["photo".to_owned()]));
    }

    #[test]
    fn resolves_only_referenced_images_and_snapshots_once() {
        Runtime::test_with_script_engine(async |engine| {
            engine.eval_async::<()>("globalThis.vars = { pic: new Image(2, 1), other: new Image(1, 1) }; vars.pic.fill(Color.Red);").await.unwrap();
            let html = engine.with(|ctx| message_text(&ctx,
                r#"<IMG alt="preview" SRC = 'vars.pic'><img src=pic><!-- <img src=missing> -->"#.into(),
                MessageBoxFormat::Automatic, BTreeMap::new())).await.unwrap();
            assert_eq!(html.format, ResolvedFormat::Html);
            engine
                .eval_async::<()>("vars.pic.fill(Color.Blue)")
                .await
                .unwrap();
            assert!(html.source.starts_with("<span>"));
            assert_eq!(html.images.len(), 1);
            assert_eq!(html.images["pic"].get_pixel(0, 0).0, [255, 0, 0, 255]);

            let markdown =
                engine
                    .with(|ctx| {
                        message_text(&ctx,
                "![Photo](vars.pic) ![Other][ref]\n\n[ref]: other\n\n    ![code](missing)".into(),
                MessageBoxFormat::Markdown, BTreeMap::new())
                    })
                    .await
                    .unwrap();
            assert_eq!(markdown.images.len(), 2);
            assert_eq!(markdown.images["pic"].get_pixel(0, 0).0, [0, 0, 255, 255]);
            assert_eq!(markdown.images["other"].dimensions(), (1, 1));

            let named = engine
                .with(|ctx| {
                    let supplied = ctx.eval("({pic: new Image(8, 4), unused: new Image(3, 1)})")?;
                    message_text(
                        &ctx,
                        "<img src=pic>".into(),
                        MessageBoxFormat::Html,
                        supplied,
                    )
                })
                .await
                .unwrap();
            assert_eq!(named.images.len(), 1);
            assert_eq!(named.images["pic"].dimensions(), (8, 4));
        });
    }

    #[test]
    fn keeps_literals_and_rejects_unsafe_or_missing_image_sources() {
        Runtime::test_with_script_engine(async |engine| {
            engine
                .eval_async::<()>("globalThis.vars = { number: 42 };")
                .await
                .unwrap();
            for source in [
                "vars.missing",
                "number",
                "https://example.com/image",
                "file:///tmp/image",
                "vars.pic()",
                "vars.number=7",
                "data:image/png;base64,abc",
            ] {
                let text = format!("<img src=\"{source}\">");
                let literal = engine
                    .with(|ctx| {
                        message_text(
                            &ctx,
                            text.clone(),
                            MessageBoxFormat::PlainText,
                            BTreeMap::new(),
                        )
                    })
                    .await
                    .unwrap();
                assert_eq!(literal.source, text);
                assert!(literal.images.is_empty());
                assert!(
                    engine
                        .with(|ctx| message_text(
                            &ctx,
                            text,
                            MessageBoxFormat::Html,
                            BTreeMap::new()
                        ))
                        .await
                        .is_err()
                );
            }
            assert_eq!(engine.eval_async::<i32>("vars.number").await.unwrap(), 42);
            for (expr, expected) in [("42", "42"), ("({toString() {return 'custom'}})", "custom")] {
                let body = engine
                    .eval_async_with(expr, |_, value| {
                        message_body(&value, MessageBoxFormat::PlainText, BTreeMap::new())
                    })
                    .await
                    .unwrap();
                assert_eq!(body.source, expected);
            }
            let err = engine.eval_async::<String>(
                "let failure = ''; try { await dialogs.messageBox(['a', new Image(1,1)]); } catch (e) { failure = String(e); } failure"
            ).await.unwrap();
            assert!(err.contains("Expected text or an Image"), "{err}");
        });
    }
}
