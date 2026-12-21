use std::sync::Arc;

use action_definition::TranslationKey;
use fluent::FluentArgs;
use gpui_kit::{
    App, Image, ImageFormat, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
        link::Link,
        text::TextView,
    },
    div, img, px,
};

use crate::{built_info, translations::Translations};

pub(super) const WEBSITE: &str = "https://actiona.app";

pub(super) fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let logo = Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../../assets/actiona.png").to_vec(),
    ));
    window.open_dialog(cx, move |dialog, _, cx| {
        let tr = cx.global::<Translations>();
        let logo = logo.clone();
        dialog
            .title(tr.text("editor-about-title"))
            .centered()
            .width(px(600.))
            .footer(
                DialogFooter::new().child(
                    Button::new("about-close")
                        .primary()
                        .label(tr.text("editor-panel-close"))
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
            .content(move |content, window, cx| {
                let tr = cx.global::<Translations>();
                let args = FluentArgs::from_iter([("license", built_info::PKG_LICENSE)]);
                let license = tr
                    .resolve_with_args(TranslationKey::new("editor-about-license"), Some(&args))
                    .unwrap_or_default()
                    .into_owned();
                let header = div()
                    .v_flex()
                    .items_center()
                    .gap_1()
                    .pb_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(img(logo.clone()).size(px(64.)))
                    .child(div().text_2xl().font_semibold().child("Actiona 4"))
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("Version {}", built_info::PKG_VERSION)),
                    )
                    .child(div().my_2().italic().child(tr.text("editor-about-tagline")))
                    .child("Jonathan \"Jmgr\" Mercier-Ganady")
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(Link::new("website").href(WEBSITE).child("actiona.app"))
                            .child("·")
                            .child(
                                Link::new("license")
                                    .href(concat!(
                                        env!("CARGO_PKG_REPOSITORY"),
                                        "/blob/main/LICENSE"
                                    ))
                                    .child(div().id("license-label").test_support().child(license)),
                            ),
                    );
                content.child(
                    div()
                        .id("about-content")
                        .max_h((window.viewport_size().height - px(180.)).max(px(0.)))
                        .overflow_y_scroll()
                        .child(header)
                        .child(div().pt_3().child(TextView::markdown(
                            "acknowledgements",
                            include_str!("../../../../ACKNOWLEDGEMENTS.md"),
                        ))),
                )
            })
    });
}
