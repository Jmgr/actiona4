mod defaults;
mod form;
mod operations;
mod view;

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests;

use ::ai::{ConnectionId, ConnectionStore, Provider};
use gpui_kit::{
    App, AppContext as _, Context, Entity, Global, ParentElement as _, Styled as _, Window,
    component::WindowExt as _, px,
};
use tokio_util::sync::CancellationToken;

use self::{form::Form, operations::Operation};
use super::ai_enabled;
use crate::translations::Translations;

/// Only an invalidation signal. Editors reload their own metadata without
/// changing the action, its selection, or script history.
pub struct ConnectionsChanged;
impl Global for ConnectionsChanged {}

pub fn open(window: &mut Window, cx: &mut App) {
    if ai_enabled(cx) {
        show_dialog(window, cx);
    }
}

fn show_dialog(window: &mut Window, cx: &mut App) -> Entity<Manager> {
    let manager = cx.new(|cx| {
        let mut manager = Manager::default();
        manager.perform(Operation::Load, window, cx);
        manager
    });
    let view = manager.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let cancel = view.clone();
        let view = view.clone();
        dialog
            .title(cx.global::<Translations>().text("editor-ai-connections"))
            .width(px(840.))
            .centered()
            // Let Enter reach the focused button. Settings has no default submit action.
            .on_ok(|_, _, cx| {
                cx.propagate();
                false
            })
            .on_cancel(move |_, _, cx| {
                cancel.update(cx, |manager, cx| {
                    if matches!(manager.activity, Activity::Saving) {
                        return false;
                    }
                    if manager.pending.take().is_some() {
                        cx.notify();
                        return false;
                    }
                    if manager.dirty(cx) {
                        manager.pending = Some(Destination::Close);
                        cx.notify();
                        return false;
                    }
                    manager.cancel_test();
                    true
                })
            })
            .content(move |content, window, _| {
                let height = (window.viewport_size().height - px(110.)).clamp(px(0.), px(510.));
                content.h(height).child(view.clone())
            })
    });
    manager
}

#[derive(Clone, Copy)]
enum Destination {
    First,
    Account(ConnectionId),
    Choose,
    New(Provider),
    Defaults,
    Delete(ConnectionId),
    Close,
}

#[derive(Default)]
enum Page {
    #[default]
    Empty,
    Choose,
    Edit(Box<Form>),
    Defaults,
    Delete {
        id: ConnectionId,
        replacement: Option<ConnectionId>,
    },
}

enum Notice {
    Info(&'static str),
    Error(&'static str),
}

#[derive(Default)]
enum Activity {
    #[default]
    Idle,
    Loading,
    Saving,
}

#[derive(Default)]
struct Manager {
    store: Option<ConnectionStore>,
    page: Page,
    pending: Option<Destination>,
    activity: Activity,
    test: Option<CancellationToken>,
    notice: Option<Notice>,
}

impl Drop for Manager {
    fn drop(&mut self) {
        self.cancel_test();
    }
}

impl Manager {
    const fn busy(&self) -> bool {
        !matches!(self.activity, Activity::Idle)
    }

    const fn can_navigate(&self, to: Destination) -> bool {
        self.pending.is_none()
            && match self.activity {
                Activity::Idle => true,
                Activity::Loading => matches!(to, Destination::Close),
                Activity::Saving => false,
            }
    }

    fn dirty(&self, cx: &App) -> bool {
        matches!(&self.page, Page::Edit(form) if form.dirty(cx))
    }

    fn navigate(&mut self, to: Destination, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_navigate(to) {
            return;
        }
        if self.dirty(cx) {
            self.pending = Some(to);
            cx.notify();
        } else {
            self.show(to, window, cx);
        }
    }

    fn show(&mut self, to: Destination, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_test();
        self.pending = None;
        self.notice = None;
        let account = |id| self.store.as_ref()?.get(id).ok();
        self.page = match to {
            Destination::Close => {
                self.page = Page::Empty;
                window.close_dialog(cx);
                return;
            }
            Destination::Choose => Page::Choose,
            Destination::New(provider) => {
                Page::Edit(Box::new(Form::new(provider, None, window, cx)))
            }
            Destination::First | Destination::Account(_) => {
                let selected = match to {
                    Destination::Account(id) => account(id),
                    _ => None,
                }
                .or_else(|| self.store.as_ref()?.list().first());
                selected.map_or(Page::Empty, |c| {
                    Page::Edit(Box::new(Form::new(c.provider, Some(c.clone()), window, cx)))
                })
            }
            Destination::Defaults => Page::Defaults,
            Destination::Delete(id) => Page::Delete {
                id,
                replacement: None,
            },
        };
        cx.notify();
    }
}
