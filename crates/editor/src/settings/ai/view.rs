use ::ai::{ConnectionStore, Provider};
use gpui_kit::{
    App, Context, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    assets::IconName,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::Input,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use strum::IntoEnumIterator as _;

use super::{
    Destination, Manager, Notice, Page,
    form::{Form, Key},
    operations::Operation,
};
use crate::{
    model_picker::{self, Kind},
    translations::Translations,
};

fn hint(text: SharedString, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .whitespace_normal()
        .child(text)
}

fn row(title: SharedString, control: impl IntoElement) -> Div {
    div()
        .h_flex()
        .gap_3()
        .w_full()
        .items_center()
        .child(div().w(px(150.)).flex_shrink_0().text_sm().child(title))
        .child(div().flex_1().min_w_0().child(control))
}

impl Manager {
    pub(super) fn navigation(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        to: Destination,
        cx: &Context<Self>,
    ) -> Button {
        Button::new(id)
            .label(label)
            .small()
            .disabled(!self.can_navigate(to))
            .on_click(cx.listener(move |manager, _, window, cx| manager.navigate(to, window, cx)))
    }

    fn sidebar(&self, store: &ConnectionStore, cx: &Context<Self>) -> Div {
        let tr = cx.global::<Translations>();
        let mut accounts = div()
            .v_flex()
            .gap_1()
            .flex_1()
            .min_h_0()
            .id("ai-accounts")
            .overflow_y_scroll();
        for provider in Provider::iter() {
            let mut group = store
                .list()
                .iter()
                .enumerate()
                .filter(|(_, c)| c.provider == provider)
                .peekable();
            if group.peek().is_none() {
                continue;
            }
            accounts = accounts.child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .px_1()
                    .pt_2()
                    .child(provider.display_name()),
            );
            for (i, c) in group {
                let active = matches!(&self.page, Page::Edit(form) if form.original.as_ref().is_some_and(|o| o.id == c.id));
                let name = if store.default_id(provider) == Some(c.id) {
                    format!("★  {}", c.name)
                } else {
                    c.name.clone()
                };
                accounts = accounts.child(
                    self.navigation(("ai-account", i), name, Destination::Account(c.id), cx)
                        .w_full()
                        .justify_start()
                        .when(active, |b| b.primary())
                        .when(!active, |b| b.ghost()),
                );
            }
        }
        div()
            .v_flex()
            .gap_2()
            .w(px(220.))
            .h_full()
            .pr_3()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(accounts)
            .child(
                self.navigation("ai-add", tr.text("editor-ai-add"), Destination::Choose, cx)
                    .outline(),
            )
            .child(
                self.navigation(
                    "ai-defaults",
                    tr.text("editor-ai-defaults"),
                    Destination::Defaults,
                    cx,
                )
                .outline(),
            )
    }

    fn providers(&self, cx: &Context<Self>) -> Div {
        let tr = cx.global::<Translations>();
        let mut body = div().v_flex().gap_3().child(
            div()
                .text_lg()
                .font_semibold()
                .child(tr.text("editor-ai-choose-provider")),
        );
        for (generation, label) in [
            (true, "editor-ai-generation"),
            (false, "editor-ai-discovery"),
        ] {
            body = body.child(hint(tr.text(label), cx));
            for provider in Provider::iter().filter(|p| p.supports_text_generation() == generation)
            {
                body = body.child(
                    self.navigation(
                        provider.id(),
                        provider.display_name(),
                        Destination::New(provider),
                        cx,
                    )
                    .outline()
                    .w_full(),
                );
            }
        }
        body
    }

    fn credentials(&self, form: &Form, cx: &Context<Self>) -> Div {
        let tr = cx.global::<Translations>();
        let title = tr.text("editor-ai-key");
        if !cfg!(target_os = "linux") {
            return row(title, hint(tr.text("editor-ai-unsupported"), cx));
        }
        let control = match &form.key {
            Key::Keep => {
                let configured = form.has_key();
                let action = if configured {
                    "editor-ai-replace-key"
                } else {
                    "editor-ai-add-key"
                };
                div()
                    .h_flex()
                    .gap_2()
                    .flex_wrap()
                    .when(configured, |line| {
                        line.child(hint(tr.text("editor-ai-configured"), cx))
                    })
                    .child(
                        Button::new("ai-enter-key")
                            .outline()
                            .small()
                            .label(tr.text(action))
                            .disabled(self.busy())
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.change_key(false, window, cx);
                            })),
                    )
                    .when(configured && !form.provider.requires_api_key(), |line| {
                        line.child(
                            Button::new("ai-remove-key")
                                .ghost()
                                .small()
                                .label(tr.text("editor-ai-remove-key"))
                                .disabled(self.busy())
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.change_key(true, window, cx);
                                })),
                        )
                    })
            }
            Key::Remove => hint(tr.text("editor-ai-removing"), cx),
            Key::Enter(input) => div().child(
                Input::new(input)
                    .aria_label(title.clone())
                    .disabled(self.busy()),
            ),
        };
        let can_undo = !matches!(form.key, Key::Keep)
            && (!form.provider.requires_api_key() || form.original.is_some());
        row(
            title,
            div()
                .h_flex()
                .gap_1()
                .child(control.flex_1().min_w_0())
                .when(can_undo, |line| {
                    line.child(
                        Button::new("ai-undo-key")
                            .small()
                            .ghost()
                            .label(tr.text("editor-ai-undo-key"))
                            .disabled(self.busy())
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.change_key(false, window, cx);
                            })),
                    )
                }),
        )
    }

    fn model(&self, form: &Form, kind: Kind, cx: &Context<Self>) -> Div {
        let tr = cx.global::<Translations>();
        let field = form.model(kind);
        let (key, refresh_id, browse_id) = match kind {
            Kind::Text => (
                "editor-ai-text-model",
                "ai-refresh-models",
                "ai-browse-models",
            ),
            Kind::Image => (
                "editor-ai-image-model",
                "ai-refresh-image-models",
                "ai-browse-image-models",
            ),
        };
        let label = tr.text(key);
        let value = field.input.read(cx).value();
        let mut controls = div().h_flex().gap_1();
        if let Some(picker) = &field.picker
            && !field.manual
        {
            let placeholder = if value.is_empty() {
                tr.text("editor-ai-no-model")
            } else {
                value
            };
            let select = model_picker::select(picker, tr)
                .small()
                .disabled(self.busy())
                .accessibility_label(label.clone())
                .placeholder(placeholder);
            let (icon, hint) = form.refresh_hint(kind, cx);
            let refresh = tr.text(hint);
            controls = controls
                .child(div().flex_1().min_w_0().child(select))
                .child(
                    Button::new(refresh_id)
                        .small()
                        .ghost()
                        .label(icon)
                        .tooltip(refresh.clone())
                        .accessibility_label(refresh)
                        .disabled(
                            self.busy()
                                || (form.provider.configurable_endpoint()
                                    && !form.can_discover_locally(cx)
                                    && (form.original.is_none() || form.dirty(cx))),
                        )
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if let Page::Edit(form) = &mut view.page {
                                if matches!(
                                    view.notice,
                                    Some(Notice::Error(
                                        "editor-ai-failed"
                                            | "editor-ai-image-failed"
                                            | "editor-ai-server-failed"
                                            | "editor-ai-local-failed"
                                    ))
                                ) {
                                    view.notice = None;
                                }
                                form.load_models(kind, model_picker::Load::Force, window, cx);
                                cx.notify();
                            }
                        })),
                );
        } else {
            controls = controls
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&field.input)
                            .aria_label(label.clone())
                            .disabled(self.busy()),
                    ),
                )
                .when(field.picker.is_some(), |line| {
                    line.child(
                        Button::new(browse_id)
                            .ghost()
                            .small()
                            .label("▾")
                            .tooltip(tr.text("editor-ai-browse"))
                            .accessibility_label(tr.text("editor-ai-browse"))
                            .disabled(self.busy())
                            .on_click(cx.listener(move |view, _, window, cx| {
                                if let Page::Edit(form) = &mut view.page {
                                    form.model_mut(kind).manual = false;
                                    form.select_model(kind, window, cx);
                                    cx.notify();
                                }
                            })),
                    )
                });
        }
        row(label, controls)
    }

    fn edit_form(&self, store: &ConnectionStore, form: &Form, cx: &Context<Self>) -> Div {
        let tr = cx.global::<Translations>();
        let provider = form.provider;
        let dirty = self.dirty(cx);
        let mut body = div()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .font_semibold()
                    .child(provider.display_name()),
            )
            .when(!provider.supports_text_generation(), |view| {
                view.child(hint(tr.text("editor-ai-discovery"), cx))
            })
            .child(row(
                tr.text("editor-ai-name"),
                Input::new(&form.name)
                    .aria_label(tr.text("editor-ai-name"))
                    .disabled(self.busy()),
            ));
        if provider.has_local_model_discovery() {
            body = body.child(self.model(form, Kind::Text, cx)).child(
                Button::new("ai-advanced")
                    .small()
                    .ghost()
                    .self_start()
                    .icon(if form.advanced {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .label(tr.text("parameter-section-advanced"))
                    .on_click(cx.listener(|view, _, _, cx| {
                        if let Page::Edit(form) = &mut view.page {
                            form.advanced = !form.advanced;
                            cx.notify();
                        }
                    })),
            );
        }
        let show_server = !provider.has_local_model_discovery() || form.advanced;
        if provider.configurable_endpoint() && show_server {
            let endpoint = form.endpoint.clone();
            let url = div()
                .h_flex()
                .gap_1()
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&endpoint)
                            .aria_label(tr.text("editor-ai-endpoint"))
                            .disabled(self.busy()),
                    ),
                )
                .when(provider.default_endpoint().is_some(), |line| {
                    line.child(
                        Button::new("ai-reset-endpoint")
                            .small()
                            .ghost()
                            .label(tr.text("editor-ai-reset"))
                            .disabled(self.busy())
                            .on_click(move |_, window, cx| {
                                endpoint.update(cx, |input, cx| input.replace_all("", window, cx));
                            }),
                    )
                });
            body = body.child(row(tr.text("editor-ai-endpoint"), url));
            if let Some(original) = &form.original
                && form.endpoint.read(cx).value().as_ref()
                    != original.endpoint.as_ref().map_or("", ai::Url::as_str)
            {
                body = body.child(hint(tr.text("editor-ai-endpoint-warning"), cx));
            }
        }
        if show_server {
            body = body.child(self.credentials(form, cx));
        }
        if provider.supports_text_generation() && !provider.has_local_model_discovery() {
            body = body.child(self.model(form, Kind::Text, cx));
        }
        if provider.supports_image_generation() {
            body = body.child(self.model(form, Kind::Image, cx));
        }
        let mut buttons = div().h_flex().gap_2().justify_end();
        if let Some(c) = &form.original {
            let id = c.id;
            let is_default = store.default_id(provider) == Some(id);
            let actions = div()
                .h_flex()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("ai-test")
                        .outline()
                        .small()
                        .disabled(self.busy() || dirty)
                        .label(tr.text(if self.test.is_some() {
                            "editor-ai-stop-test"
                        } else {
                            "editor-ai-test"
                        }))
                        .on_click(cx.listener(|view, _, window, cx| view.toggle_test(window, cx))),
                )
                .when(is_default, |line| {
                    line.child(hint(tr.text("editor-ai-default-account"), cx))
                })
                .when(!is_default, |line| {
                    line.child(
                        Button::new("ai-make-default")
                            .small()
                            .outline()
                            .label(tr.text("editor-ai-make-default"))
                            .disabled(self.busy() || dirty)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.perform(Operation::Default(id), window, cx);
                            })),
                    )
                });
            body = body.child(actions);
            buttons = buttons
                .child(
                    self.navigation(
                        "ai-delete",
                        tr.text("editor-ai-delete"),
                        Destination::Delete(id),
                        cx,
                    )
                    .danger()
                    .outline(),
                )
                .child(div().flex_1());
            if dirty {
                buttons = buttons.child(
                    Button::new("ai-discard-edits")
                        .small()
                        .outline()
                        .label(tr.text("editor-ai-discard"))
                        .disabled(self.busy())
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.show(Destination::Account(id), window, cx);
                        })),
                );
            }
        } else {
            buttons = buttons.child(
                Button::new("ai-cancel")
                    .small()
                    .outline()
                    .label(tr.text("common-cancel"))
                    .disabled(self.busy())
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.show(Destination::Choose, window, cx);
                    })),
            );
        }
        let can_save = !self.busy()
            && !form.awaiting_suggestion()
            && (dirty || form.original.is_none())
            && (cfg!(target_os = "linux") || !provider.requires_api_key() || form.has_key());
        body.child(
            buttons.child(
                Button::new("ai-save")
                    .small()
                    .primary()
                    .label(tr.text("editor-ai-save"))
                    .disabled(!can_save)
                    .on_click(cx.listener(|view, _, window, cx| view.save(window, cx))),
            ),
        )
    }

    fn discard(to: Destination, cx: &Context<Self>) -> Div {
        let tr = cx.global::<Translations>();
        div()
            .v_flex()
            .gap_4()
            .child(
                div()
                    .font_semibold()
                    .child(tr.text("editor-ai-discard-question")),
            )
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(
                        Button::new("ai-keep")
                            .outline()
                            .label(tr.text("editor-ai-keep"))
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.pending = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("ai-discard")
                            .danger()
                            .label(tr.text("editor-ai-discard"))
                            .on_click(
                                cx.listener(move |view, _, window, cx| view.show(to, window, cx)),
                            ),
                    ),
            )
    }
}

impl Render for Manager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        let mut body = div().h_flex().flex_1().min_h_0().gap_4().items_start();
        if let Some(store) = &self.store {
            let content = if let Some(to) = self.pending {
                Self::discard(to, cx)
            } else {
                match &self.page {
                    Page::Choose => self.providers(cx),
                    Page::Defaults => self.defaults(store, cx),
                    Page::Delete { id, replacement } => {
                        self.delete_confirmation(store, *id, *replacement, cx)
                    }
                    Page::Edit(form) => self.edit_form(store, form, cx),
                    Page::Empty => div()
                        .v_flex()
                        .gap_3()
                        .child(
                            div()
                                .text_lg()
                                .font_semibold()
                                .child(tr.text("editor-ai-first")),
                        )
                        .child(hint(tr.text("editor-ai-connections-help"), cx))
                        .child(
                            self.navigation(
                                "ai-first-add",
                                tr.text("editor-ai-add"),
                                Destination::Choose,
                                cx,
                            )
                            .primary(),
                        ),
                }
            };
            body = body.child(self.sidebar(store, cx)).child(
                div()
                    .id("ai-fields")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .child(content),
            );
        }
        let status = if self.busy() {
            Some(&Notice::Info("editor-ai-working"))
        } else {
            self.notice.as_ref()
        };
        let footer = div()
            .h_flex()
            .gap_2()
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .whitespace_normal()
                    .when_some(status, |line, status| match status {
                        Notice::Info(key) => line.child(tr.text(key)),
                        Notice::Error(key) => {
                            line.text_color(cx.theme().danger).child(tr.text(key))
                        }
                    }),
            );
        div().v_flex().size_full().gap_3().child(body).child(
            footer.child(
                self.navigation(
                    "ai-close",
                    tr.text("editor-panel-close"),
                    Destination::Close,
                    cx,
                )
                .outline(),
            ),
        )
    }
}
