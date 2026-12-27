use ::ai::{
    Capability, Client, Connection, ConnectionId, ConnectionScope, ConnectionStore,
    CreateConnection, Error, SecretError, UnlockPolicy, UpdateConnection,
};
use async_compat::Compat;
use gpui_kit::{AppContext as _, Context, Window};
use tokio_util::sync::CancellationToken;

use super::{Activity, ConnectionsChanged, Destination, Manager, Notice, Page, ai_enabled};

pub(super) enum Operation {
    Load,
    Create(CreateConnection),
    Update(Connection, UpdateConnection),
    Delete(Connection, Option<ConnectionId>),
    Default(ConnectionId),
    Automatic(ConnectionScope, Option<ConnectionId>),
}

impl Operation {
    async fn apply(self, store: &mut ConnectionStore) -> ai::Result<Destination> {
        match self {
            Self::Load => Ok(Destination::First),
            Self::Create(request) => store.create(request).await.map(Destination::Account),
            Self::Update(original, request) => {
                check_snapshot(store, &original)?;
                store.update(original.id, request).await?;
                Ok(Destination::Account(original.id))
            }
            Self::Delete(original, replacement) => {
                check_snapshot(store, &original)?;
                store.delete(original.id, replacement).await?;
                Ok(Destination::First)
            }
            Self::Default(id) => {
                store.set_default(id).await?;
                Ok(Destination::Account(id))
            }
            Self::Automatic(scope, id) => {
                store
                    .set_capability_default(scope, Capability::TextGeneration, id)
                    .await?;
                Ok(Destination::Defaults)
            }
        }
    }

    async fn run(self) -> ai::Result<(ConnectionStore, Destination, Option<Notice>)> {
        let mut store = ConnectionStore::open(UnlockPolicy::Interactive).await?;
        let notice = (!matches!(self, Self::Load)).then_some(Notice::Info("editor-ai-saved"));
        let cleanup_target = match &self {
            Self::Update(c, _) => Destination::Account(c.id),
            _ => Destination::First,
        };
        match self.apply(&mut store).await {
            Ok(to) => Ok((store, to, notice)),
            // The store has already committed the new snapshot. Never retry a write.
            Err(Error::Cleanup { .. }) => Ok((
                store,
                cleanup_target,
                Some(Notice::Error("editor-ai-cleanup")),
            )),
            Err(error) => Err(error),
        }
    }
}

// A CLI edit while the dialog was open must not silently change which
// endpoint gets tested or receives a replacement credential.
fn check_snapshot(store: &ConnectionStore, original: &Connection) -> ai::Result<()> {
    if store.get(original.id)? != original {
        return Err(Error::MissingConnection);
    }
    Ok(())
}

impl Manager {
    pub(super) fn perform(
        &mut self,
        operation: Operation,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy() || !ai_enabled(cx) {
            return;
        }
        self.cancel_test();
        self.activity = match operation {
            Operation::Load => Activity::Loading,
            _ => Activity::Saving,
        };
        self.notice = None;
        cx.notify();
        let work = cx.background_spawn(async move { Compat::new(operation.run()).await });
        cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update_in(cx, |manager, window, cx| {
                manager.activity = Activity::Idle;
                match result {
                    Ok((store, to, notice)) => {
                        manager.store = Some(store);
                        manager.show(to, window, cx);
                        manager.notice = notice;
                        // Opening the manager also picks up changes made through the CLI.
                        cx.set_global(ConnectionsChanged);
                    }
                    Err(error) => manager.notice = Some(Notice::Error(error_key(&error))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn cancel_test(&mut self) {
        if let Some(token) = self.test.take() {
            token.cancel();
        }
    }

    pub(super) fn toggle_test(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.test.is_some() {
            self.cancel_test();
            cx.notify();
            return;
        }
        let Page::Edit(form) = &self.page else { return };
        let Some(account) = form.original.clone() else {
            return;
        };
        if self.busy() || self.dirty(cx) || !ai_enabled(cx) {
            return;
        }
        self.notice = None;
        let token = CancellationToken::new();
        self.test = Some(token.clone());
        cx.notify();
        let cancel = token.clone();
        let work = cx.background_spawn(async move {
            Compat::new(async {
                let store = ConnectionStore::open(UnlockPolicy::Interactive).await?;
                check_snapshot(&store, &account)?;
                Client::new()?
                    .test_connection(&store, account.id, &cancel)
                    .await
            })
            .await
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            if token.is_cancelled() {
                return;
            }
            let _ = view.update(cx, |manager, cx| {
                manager.test = None;
                manager.notice = Some(match result {
                    Ok(()) => Notice::Info("editor-ai-test-ok"),
                    Err(error) => Notice::Error(error_key(&error)),
                });
                cx.notify();
            });
        })
        .detach();
    }
}

pub(super) const fn error_key(error: &Error) -> &'static str {
    match error {
        Error::EmptyName => "editor-ai-empty-name",
        Error::DuplicateName => "editor-ai-duplicate",
        Error::KeyRequired | Error::InvalidCredential | Error::MissingCredential => {
            "editor-ai-key-required"
        }
        Error::FixedEndpoint | Error::InvalidEndpoint => "editor-ai-invalid-url",
        Error::InsecureEndpoint => "editor-ai-insecure",
        Error::EndpointChanged => "editor-ai-change-key",
        Error::InvalidModel => "editor-ai-invalid-model",
        Error::Disabled => "editor-ai-disabled",
        Error::Secret(SecretError::UnsupportedPlatform) => "editor-ai-unsupported",
        Error::Secret(SecretError::Locked) => "editor-ai-locked",
        Error::Secret(SecretError::Cancelled) | Error::Cancelled => "editor-ai-cancelled",
        Error::Secret(_) => "editor-ai-keyring",
        Error::Rollback { .. } => "editor-ai-rollback",
        Error::Cleanup { .. } => "editor-ai-cleanup",
        Error::MissingConnection
        | Error::ReplacementRequired
        | Error::InvalidDefault
        | Error::InvalidCapabilityDefault => "editor-ai-changed",
        Error::Authentication => "editor-ai-auth",
        Error::PermissionDenied => "editor-ai-forbidden",
        Error::RateLimited => "editor-ai-rate",
        Error::Timeout => "editor-ai-timeout",
        Error::Redirect => "editor-ai-redirect",
        Error::InvalidResponse | Error::ResponseLimit => "editor-ai-response",
        Error::Unavailable(_) | Error::Transport | Error::Http(_) => "editor-ai-network",
        Error::Lock(_) | Error::Save => "editor-ai-save-failed",
        _ => "editor-ai-load-failed",
    }
}
