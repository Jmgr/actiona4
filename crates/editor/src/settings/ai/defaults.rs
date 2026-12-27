use std::iter;

use ::ai::{
    Capability, Connection, ConnectionId, ConnectionScope, ConnectionStore, ConnectionTarget, Error,
};
use gpui_kit::{
    Context, Div, ParentElement as _, SharedString, Styled as _,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
};

use super::{Destination, Manager, Page, operations::Operation};
use crate::translations::Translations;

fn eligible(connection: &Connection, scope: ConnectionScope) -> bool {
    connection.provider.supports_text_generation()
        && connection
            .locality()
            .is_ok_and(|where_| scope.matches(where_))
}

fn account_name(c: &Connection) -> String {
    format!("{} · {}", c.provider.display_name(), c.name)
}

impl Manager {
    pub(super) fn defaults(&self, store: &ConnectionStore, cx: &Context<Self>) -> Div {
        let tr = cx.global::<Translations>();
        let mut columns = div().h_flex().gap_4().items_start();
        for (scope, key) in [
            (ConnectionScope::Any, "ai-any-connection"),
            (ConnectionScope::Cloud, "ai-cloud-connection"),
            (ConnectionScope::Local, "ai-local-connection"),
        ] {
            let selected = store.capability_default(scope, Capability::TextGeneration);
            let resolved = store.resolve_for(
                &ConnectionTarget::Automatic { connection: scope },
                Capability::TextGeneration,
            );
            let hint = match resolved {
                Ok(c) if c.provider.supports_text_generation() => {
                    SharedString::from(account_name(c))
                }
                Ok(_) => tr.text("editor-ai-unsupported-default"),
                Err(Error::AmbiguousConnection) => tr.text("editor-ai-ambiguous"),
                Err(_) => tr.text("editor-ai-no-match"),
            };
            let mut column = div()
                .v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(div().font_semibold().child(tr.text(key)))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .whitespace_normal()
                        .child(hint),
                );
            let options = iter::once((None, tr.text("editor-ai-automatic"))).chain(
                store
                    .list()
                    .iter()
                    .filter(|c| eligible(c, scope))
                    .map(|c| (Some(c.id), SharedString::from(account_name(c)))),
            );
            for (index, (id, label)) in options.enumerate() {
                let active = selected == id;
                let prefix = match scope {
                    ConnectionScope::Any => "ai-any",
                    ConnectionScope::Cloud => "ai-cloud",
                    ConnectionScope::Local => "ai-local",
                };
                column = column.child(
                    Button::new((prefix, index))
                        .small()
                        .w_full()
                        .when(active, |b| b.primary())
                        .when(!active, |b| b.outline())
                        .label(label)
                        .disabled(self.busy())
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if !active {
                                view.perform(Operation::Automatic(scope, id), window, cx);
                            }
                        })),
                );
            }
            columns = columns.child(column);
        }
        div()
            .v_flex()
            .gap_4()
            .child(
                div()
                    .text_lg()
                    .font_semibold()
                    .child(tr.text("editor-ai-defaults")),
            )
            .child(
                div()
                    .text_sm()
                    .whitespace_normal()
                    .child(tr.text("editor-ai-defaults-help")),
            )
            .child(columns)
    }

    pub(super) fn delete_confirmation(
        &self,
        store: &ConnectionStore,
        id: ConnectionId,
        replacement: Option<ConnectionId>,
        cx: &Context<Self>,
    ) -> Div {
        let tr = cx.global::<Translations>();
        let Ok(current) = store.get(id) else {
            return div();
        };
        let others = store
            .list()
            .iter()
            .filter(|c| c.provider == current.provider && c.id != id)
            .collect::<Vec<_>>();
        let choose = store.default_id(current.provider) == Some(id) && others.len() > 1;
        let mut body = div()
            .v_flex()
            .gap_3()
            .child(div().text_lg().font_semibold().child(account_name(current)))
            .child(
                div()
                    .whitespace_normal()
                    .child(tr.text("editor-ai-delete-help")),
            );
        if choose {
            body = body.child(tr.text("editor-ai-replacement"));
            for (i, c) in others.into_iter().enumerate() {
                let next = c.id;
                body = body.child(
                    Button::new(("ai-replacement", i))
                        .label(c.name.clone())
                        .small()
                        .disabled(self.busy())
                        .when(replacement == Some(next), |b| b.primary())
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.page = Page::Delete {
                                id,
                                replacement: Some(next),
                            };
                            cx.notify();
                        })),
                );
            }
        }
        let current = current.clone();
        body.child(
            div()
                .h_flex()
                .gap_2()
                .justify_end()
                .child(self.navigation(
                    "ai-cancel-delete",
                    tr.text("editor-save-cancel"),
                    Destination::Account(id),
                    cx,
                ))
                .child(
                    Button::new("ai-delete-confirm")
                        .danger()
                        .label(tr.text("editor-ai-delete"))
                        .disabled(self.busy() || (choose && replacement.is_none()))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.perform(
                                Operation::Delete(current.clone(), replacement),
                                window,
                                cx,
                            );
                        })),
                ),
        )
    }
}
