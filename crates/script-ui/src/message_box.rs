use std::{cell::Cell, collections::BTreeMap, iter::repeat_n, rc::Rc, sync::Arc};

use color_eyre::Result;
use extension::protocols::ui::MessageBody;
use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, ImageSource, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, RenderImage, SharedString, Styled as _, Window,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Icon, amber, blue,
        button::{Button, ButtonVariants as _},
        red,
        text::TextView,
    },
    div, font, px,
};
use ui_types::{
    ButtonLabels, MessageBoxButtons, MessageBoxFormat, MessageBoxIcon, MessageBoxOptions,
    MessageBoxResult,
};

use crate::{
    OpenWindow, Translations,
    dialog::{BODY_PADDING, BUTTON_WIDTH, Layout, Measure, footer, surface},
    open_window,
    viewer::render_image,
};

fn button_choices(
    buttons: MessageBoxButtons,
    labels: ButtonLabels,
    tr: &Translations,
) -> Vec<(MessageBoxResult, SharedString)> {
    let mut choices = Vec::new();
    let mut add = |result, label: Option<String>, key| {
        let label = label
            .filter(|s| !s.is_empty())
            .map_or_else(|| tr.text(key), SharedString::from);
        choices.push((result, label));
    };
    if buttons.has_no() {
        add(MessageBoxResult::Yes, labels.yes, "common-yes");
        add(MessageBoxResult::No, labels.no, "common-no");
    } else {
        add(MessageBoxResult::Ok, labels.ok, "common-ok");
    }
    if buttons.has_cancel() {
        add(MessageBoxResult::Cancel, labels.cancel, "common-cancel");
    }
    choices
}

pub fn open(options: MessageBoxOptions<MessageBody>, cx: &mut App) -> Result<OpenWindow> {
    let MessageBoxOptions {
        title,
        text,
        buttons,
        labels,
        icon,
    } = options;
    let answer = Rc::new(Cell::new(buttons.dismissed_result()));
    let output = Rc::clone(&answer);
    let choices = button_choices(buttons, labels, cx.global::<Translations>());
    let family = message_font(text.format, cx);
    let layout = layout(&text, &choices, &family, cx);
    let handle = open_window(title, layout, cx, move |window, cx| {
        cx.new(|cx| {
            let actions = choices
                .into_iter()
                .map(|(result, label)| {
                    let focus = cx.focus_handle().tab_stop(true);
                    if result == buttons.accepted_result() {
                        focus.focus(window, cx);
                    }
                    (result, label, focus)
                })
                .collect();
            MessageBox {
                body: Body::new(text),
                family,
                icon,
                actions,
                answer: output,
            }
        })
    })?;
    Ok(OpenWindow { handle, answer })
}

// Some system fonts (notably variable fonts on Linux) resolve both weights
// to one face in GPUI. Keep the theme font whenever it can show emphasis.
fn message_font(format: MessageBoxFormat, cx: &App) -> SharedString {
    let preferred = cx.theme().font_family.clone();
    if format == MessageBoxFormat::PlainText {
        return preferred;
    }
    let system = cx.text_system();
    let has_bold = |family: &SharedString| {
        let face = font(family.clone());
        system.resolve_font(&face) != system.resolve_font(&face.bold())
    };
    if has_bold(&preferred) {
        return preferred;
    }
    ["Noto Sans", "DejaVu Sans", "Liberation Sans", "Arial"]
        .into_iter()
        .map(SharedString::from)
        .find(has_bold)
        .unwrap_or(preferred)
}

fn layout(
    body: &MessageBody,
    choices: &[(MessageBoxResult, SharedString)],
    family: &SharedString,
    cx: &App,
) -> Layout {
    let measure = Measure::new(family.clone(), cx);
    let button_row = choices.iter().fold(px(20.), |width, (_, label)| {
        width + (measure.text(label, px(230.)).width + px(30.)).max(BUTTON_WIDTH) + px(8.)
    });
    let mut extent = measure.text(&body.source, px(510.));
    for image in body.images.values() {
        extent.width = extent.width.max(px(image.width() as f32));
        extent.height += px(image.height() as f32);
    }
    // Rich text can put an image in a separate paragraph with a gap above it.
    if !body.images.is_empty() {
        extent.height += px(18.);
    }
    // Leave room for the icon, its gap and the body padding.
    extent.width = extent.width.min(px(720.)) + px(96.);
    let mut layout = Layout::new(extent, button_row.max(px(272.)), cx);
    // Markup can wrap differently from the source string measured above.
    layout.resizable |= body.format != MessageBoxFormat::PlainText;
    layout
}

fn plain_text_html(text: &str) -> String {
    // HTML collapses whitespace. Preserve indentation while keeping ordinary word breaks.
    let mut html = String::from("<span>");
    for (index, line) in text.split('\n').enumerate() {
        if index != 0 {
            html.push_str("<br>");
        }
        let line = line
            .trim_end_matches('\r')
            .replace('\t', "\u{a0}\u{a0}\u{a0}\u{a0}");
        let content = line.trim_start_matches(' ');
        html.extend(repeat_n('\u{a0}', line.len() - content.len()));
        html.push_str(&html_escape::encode_text(content).replace("  ", " \u{a0}"));
    }
    html.push_str("</span>");
    html
}

struct Body {
    format: MessageBoxFormat,
    source: SharedString,
    images: Arc<BTreeMap<String, Arc<RenderImage>>>,
}

impl Body {
    fn new(body: MessageBody) -> Self {
        let source = match body.format {
            MessageBoxFormat::PlainText => plain_text_html(&body.source),
            MessageBoxFormat::Html | MessageBoxFormat::Markdown => body.source,
        };
        let images = body
            .images
            .into_iter()
            .map(|(name, pixels)| (name, render_image(pixels)))
            .collect();
        Self {
            format: body.format,
            source: source.into(),
            images: Arc::new(images),
        }
    }

    fn view(&self) -> impl IntoElement + use<> {
        let images = Arc::clone(&self.images);
        let view = match self.format {
            MessageBoxFormat::PlainText | MessageBoxFormat::Html => {
                TextView::html("message", self.source.clone())
            }
            MessageBoxFormat::Markdown => TextView::markdown("message", self.source.clone()),
        };
        view.size_full()
            .selectable(true)
            .scrollable(true)
            // Message markup is display-only. Never launch a link or load a URI.
            .on_link_click(|_, _, _, _| {})
            .image_source(move |uri| {
                let name = uri.strip_prefix("vars.").unwrap_or(uri);
                images.get(name).map_or_else(
                    || ImageSource::Custom(Arc::new(|_, _| None)),
                    |image| ImageSource::Render(Arc::clone(image)),
                )
            })
    }
}

struct MessageBox {
    body: Body,
    family: SharedString,
    icon: MessageBoxIcon,
    actions: Vec<(MessageBoxResult, SharedString, FocusHandle)>,
    answer: Rc<Cell<MessageBoxResult>>,
}

impl Render for MessageBox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shade = if cx.theme().is_dark() { 300 } else { 700 };
        let (icon, color) = match self.icon {
            MessageBoxIcon::Info => ("icons/info.svg", blue(shade)),
            MessageBoxIcon::Warning => ("icons/triangle-alert.svg", amber(shade)),
            MessageBoxIcon::Error => ("icons/circle-x.svg", red(shade)),
        };
        let buttons = self
            .actions
            .iter()
            .enumerate()
            .map(|(i, (result, label, focus))| {
                let result = *result;
                let answer = Rc::clone(&self.answer);
                let button = Button::new(("message-button", i))
                    .min_w(BUTTON_WIDTH)
                    .track_focus(focus)
                    .label(label.clone())
                    .on_click(move |_, window, _| {
                        answer.set(result);
                        window.remove_window();
                    });
                if i == 0 {
                    button.info().outline()
                } else {
                    button.outline()
                }
            });
        div()
            .v_flex()
            .size_full()
            .text_size(px(15.))
            .bg(surface(cx))
            .text_color(cx.theme().foreground)
            .capture_key_down(cx.listener(|message, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => window.remove_window(),
                    "enter" => {
                        let selected = message
                            .actions
                            .iter()
                            .find(|(_, _, focus)| focus.is_focused(window))
                            .unwrap_or(&message.actions[0]);
                        message.answer.set(selected.0);
                        window.remove_window();
                    }
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .p(BODY_PADDING)
                    .gap(px(14.))
                    .flex_1()
                    .min_h_0()
                    .child(
                        Icon::default()
                            .path(icon)
                            .size(px(36.))
                            .flex_none()
                            .text_color(color),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pt(px(4.))
                            .font_family(self.family.clone())
                            .child(self.body.view()),
                    ),
            )
            .child(footer(cx).children(buttons))
    }
}

#[cfg(test)]
mod tests {

    use gpui_kit::{TestAppContext, VisualTestContext};
    use image::RgbaImage;

    use super::*;

    #[test]
    fn custom_labels_override_localized_defaults() {
        let tr = Translations::load(Some("fr-FR")).unwrap();
        let labels = ButtonLabels {
            yes: Some("Proceed".into()),
            no: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(
            button_choices(MessageBoxButtons::YesNoCancel, labels, &tr),
            [
                (MessageBoxResult::Yes, "Proceed".into()),
                (MessageBoxResult::No, "Non".into()),
                (MessageBoxResult::Cancel, "Annuler".into()),
            ]
        );
    }

    #[gpui_kit::test]
    fn size_accounts_for_message_buttons_and_inline_images(cx: &TestAppContext) {
        cx.update(|cx| {
            crate::init_test(cx);
            let mut short = MessageBody {
                source: "Text".into(),
                ..Default::default()
            };
            let yes = (MessageBoxResult::Yes, "y".into());
            let no = (MessageBoxResult::No, "n".into());
            let family = message_font(short.format, cx);
            let small = layout(&short, &[yes.clone(), no.clone()], &family, cx);
            assert!(!small.resizable);
            assert_eq!(small.initial, small.minimum);
            let three = [yes, no, (MessageBoxResult::Cancel, "Cancel".into())];
            short
                .images
                .insert("pic".into(), RgbaImage::new(240, 150).into());
            let question = layout(&short, &three, &family, cx);
            assert!(question.minimum.width >= BUTTON_WIDTH * 3.);
            assert!(question.initial.width > small.initial.width);
            assert!(question.initial.height > small.initial.height);
        });
    }

    #[test]
    fn plain_text_is_escaped_and_preserves_whitespace() {
        assert_eq!(
            plain_text_html("  <img>&\r\nNext  line"),
            "<span>\u{a0}\u{a0}&lt;img&gt;&amp;<br>Next \u{a0}line</span>"
        );
    }

    #[gpui_kit::test]
    fn answers_with_focused_button_or_dismisses(cx: &TestAppContext) {
        cx.update(crate::init_test);
        for (keys, result) in [
            ("enter", MessageBoxResult::Yes),
            ("tab enter", MessageBoxResult::No),
            ("escape", MessageBoxResult::Cancel),
        ] {
            let dialog = cx.update(|cx| {
                open(
                    MessageBoxOptions {
                        buttons: MessageBoxButtons::YesNoCancel,
                        text: MessageBody {
                            source: "Continue?".into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    cx,
                )
                .unwrap()
            });
            let mut window = VisualTestContext::from_window(dialog.handle, cx);
            window.run_until_parked();
            window.simulate_keystrokes(keys);
            assert_eq!(dialog.answer.get(), result, "{keys}");
            cx.update(|cx| assert!(cx.windows().is_empty()));
        }
    }
}
