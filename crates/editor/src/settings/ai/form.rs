use ::ai::{
    Connection, CreateConnection, CredentialUpdate, Error, ModelUpdate, Provider, Secret,
    UpdateConnection, Url,
};
use async_compat::Compat;
use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable as _, Subscription, Window,
    component::{
        input::{InputEvent, InputState},
        select::{SearchableVec, SelectEvent},
    },
};

use super::{
    Manager, Notice, Page,
    operations::{Operation, error_key},
};
use crate::{
    model_picker::{self, Choice, Choices, Kind, Load, Refresh},
    translations::Translations,
};

pub(super) enum Key {
    Keep,
    Enter(Entity<InputState>),
    Remove,
}

impl Key {
    fn entry(window: &mut Window, cx: &mut Context<Manager>) -> Self {
        Self::Enter(cx.new(|cx| InputState::new(window, cx).masked(true)))
    }
}

pub(super) struct ModelField {
    pub input: Entity<InputState>,
    pub picker: Option<model_picker::Picker>,
    pub manual: bool,
}

impl ModelField {
    fn value(&self, cx: &App) -> Option<String> {
        let id = self.input.read(cx).value().trim().to_owned();
        (!id.is_empty()).then_some(id)
    }

    fn update(&self, saved: Option<&str>, cx: &App) -> ModelUpdate {
        let value = self.value(cx);
        if value.as_deref() == saved {
            ModelUpdate::Keep
        } else {
            value.map_or(ModelUpdate::Clear, ModelUpdate::Set)
        }
    }
}

pub(super) struct Form {
    pub original: Option<Connection>,
    pub provider: Provider,
    pub name: Entity<InputState>,
    pub endpoint: Entity<InputState>,
    pub text: ModelField,
    pub image: ModelField,
    pub key: Key,
    pub advanced: bool,
    // Stop suggesting defaults once the user has made a choice, including "none".
    auto_select: bool,
    _subscriptions: Vec<Subscription>,
    pub refresh: Refresh,
}

impl Form {
    pub(super) fn new(
        provider: Provider,
        original: Option<Connection>,
        window: &mut Window,
        cx: &mut Context<Manager>,
    ) -> Self {
        let saved = original.as_ref();
        let mut subscriptions = Vec::new();
        let mut input = |value: &str| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()));
            subscriptions.push(cx.subscribe(&input, |manager, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    manager.cancel_test();
                    manager.notice = None;
                    cx.notify();
                }
            }));
            input
        };
        let name = input(saved.map_or("", |c| c.name.as_str()));
        let endpoint = input(
            saved
                .and_then(|c| c.endpoint.as_ref())
                .map_or("", Url::as_str),
        );
        let model = input(
            saved
                .and_then(|c| c.text_model.as_deref())
                .unwrap_or_default(),
        );
        let image = input(
            saved
                .and_then(|c| c.image_model.as_deref())
                .unwrap_or_default(),
        );
        if let Some(url) = provider.default_endpoint() {
            endpoint.update(cx, |input, cx| input.set_placeholder(url, window, cx));
        }
        if provider.has_local_model_discovery() {
            subscriptions.push(cx.subscribe_in(
                &endpoint,
                window,
                |manager, _, event, window, cx| {
                    if matches!(event, InputEvent::Change)
                        && let Page::Edit(form) = &mut manager.page
                    {
                        form.reset_local_models(window, cx);
                    }
                },
            ));
        }
        let key = if provider.requires_api_key() && saved.is_none() && cfg!(target_os = "linux") {
            Key::entry(window, cx)
        } else {
            Key::Keep
        };
        let mut field = |kind: Kind, input| {
            let picker = kind.supports(provider).then(|| {
                let picker = model_picker::new(window, cx);
                subscriptions.push(cx.subscribe_in(
                    &picker,
                    window,
                    move |manager, _, event, window, cx| {
                        let SelectEvent::Confirm(Some(choice)) = event else {
                            return;
                        };
                        let Page::Edit(form) = &mut manager.page else {
                            return;
                        };
                        if kind == Kind::Text {
                            form.auto_select = false;
                        }
                        let field = form.model_mut(kind);
                        match choice {
                            Choice::Model(_, id) => field
                                .input
                                .update(cx, |input, cx| input.set_value(id.clone(), window, cx)),
                            Choice::Default => field
                                .input
                                .update(cx, |input, cx| input.set_value("", window, cx)),
                            Choice::Manual => {
                                field.manual = true;
                                field.input.focus_handle(cx).focus(window, cx);
                            }
                        }
                        cx.notify();
                    },
                ));
                picker
            });
            let manual =
                picker.is_none() || (provider == Provider::OpenAiCompatible && saved.is_none());
            ModelField {
                input,
                picker,
                manual,
            }
        };
        let text = field(Kind::Text, model);
        let image = field(Kind::Image, image);
        let auto_select = provider.has_local_model_discovery() && saved.is_none();
        let mut form = Self {
            provider,
            original,
            name,
            endpoint,
            text,
            image,
            key,
            auto_select,
            advanced: false,
            _subscriptions: subscriptions,
            refresh: Refresh::Idle,
        };
        if provider.has_local_model_discovery() {
            form.reset_local_models(window, cx);
        } else {
            form.load_models(Kind::Text, Load::Cached, window, cx);
        }
        form
    }

    pub(super) const fn model(&self, kind: Kind) -> &ModelField {
        match kind {
            Kind::Text => &self.text,
            Kind::Image => &self.image,
        }
    }

    pub(super) const fn model_mut(&mut self, kind: Kind) -> &mut ModelField {
        match kind {
            Kind::Text => &mut self.text,
            Kind::Image => &mut self.image,
        }
    }

    pub(super) fn can_discover_locally(&self, cx: &App) -> bool {
        if !self.provider.has_local_model_discovery()
            || self.has_key()
            || !matches!(self.key, Key::Keep)
        {
            return false;
        }
        let url = self.endpoint.read(cx).value();
        let url = url.trim();
        url.is_empty()
            || self.provider.default_endpoint().is_some_and(|default| {
                url.strip_suffix('/').unwrap_or(url) == default.trim_end_matches('/')
            })
    }

    pub(super) const fn awaiting_suggestion(&self) -> bool {
        self.auto_select && matches!(self.refresh, Refresh::Loading { .. })
    }

    fn reset_local_models(&mut self, window: &mut Window, cx: &mut Context<Manager>) {
        // Drop the previous request and its rows when the destination changes.
        self.refresh = Refresh::Idle;
        self.set_choices(&Choices::default(), None, window, cx);
        if self.can_discover_locally(cx) {
            self.load_models(Kind::Text, Load::Cached, window, cx);
        }
    }

    fn set_choices(
        &self,
        choices: &Choices,
        refresh: Option<Kind>,
        window: &mut Window,
        cx: &mut Context<Manager>,
    ) {
        if self.auto_select {
            let id = choices.sole_text_model().unwrap_or_default();
            if self.text.input.read(cx).value().as_ref() != id {
                self.text
                    .input
                    .update(cx, |input, cx| input.set_value(id.to_owned(), window, cx));
            }
        }
        for kind in [Kind::Text, Kind::Image] {
            // Refreshing text suggestions must not erase the account's image list.
            if refresh.is_some_and(|requested| requested != kind) {
                continue;
            }
            let Some(picker) = &self.model(kind).picker else {
                continue;
            };
            let tr = cx.global::<Translations>();
            let groups = choices.groups(kind, tr.text("editor-ai-no-model"), tr);
            picker.update(cx, |picker, cx| {
                picker.set_items(SearchableVec::new(groups), window, cx);
            });
            self.select_model(kind, window, cx);
        }
    }

    pub(super) fn load_models(
        &mut self,
        kind: Kind,
        load: Load,
        window: &Window,
        cx: &Context<Manager>,
    ) {
        if self.text.picker.is_none() && self.image.picker.is_none() {
            return;
        }
        let Some(token) = self.refresh.start(load) else {
            return;
        };
        let current = token.clone();
        let id = self.original.as_ref().map(|connection| connection.id);
        let provider = self.provider;
        let local = self.can_discover_locally(cx);
        let task = cx.background_spawn(async move {
            let list = async {
                if local {
                    Choices::local_models(provider).await
                } else {
                    Choices::for_form(kind, provider, id, load).await
                }
            };
            Compat::new(token.run_until_cancelled(Box::pin(list))).await
        });
        cx.spawn_in(window, async move |view, cx| {
            let Some(result) = task.await else { return };
            if current.is_cancelled() {
                return;
            }
            let _ = view.update_in(cx, |manager, window, cx| {
                let Page::Edit(form) = &mut manager.page else {
                    return;
                };
                if let Ok(choices) = result {
                    form.refresh = Refresh::Idle;
                    form.set_choices(&choices, (load == Load::Force).then_some(kind), window, cx);
                } else {
                    form.refresh = Refresh::Failed;
                    manager.notice = Some(Notice::Error(form.refresh_hint(kind, cx).1));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn refresh_hint(&self, kind: Kind, cx: &App) -> (&'static str, &'static str) {
        if self.can_discover_locally(cx) {
            return match self.refresh {
                Refresh::Idle => ("↻", "editor-ai-local-refresh"),
                Refresh::Loading { .. } => self.refresh.button(),
                Refresh::Failed => ("!", "editor-ai-local-failed"),
            };
        }
        if self.provider.configurable_endpoint() {
            self.refresh.server_button()
        } else if kind == Kind::Image
            && self.provider == Provider::OpenAi
            && self.original.is_some()
        {
            self.refresh.image_button()
        } else {
            self.refresh.button()
        }
    }

    pub(super) fn select_model(&self, kind: Kind, window: &mut Window, cx: &mut App) {
        let field = self.model(kind);
        if let Some(picker) = &field.picker {
            let id = field.input.read(cx).value();
            let choice = if id.is_empty() {
                Choice::Default
            } else {
                Choice::Model(self.provider, id.to_string())
            };
            picker.update(cx, |picker, cx| {
                picker.set_selected_value(&choice, window, cx);
            });
        }
    }

    pub(super) fn has_key(&self) -> bool {
        self.original
            .as_ref()
            .is_some_and(|c| c.secret_id.is_some())
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        let saved = self.original.as_ref();
        self.name.read(cx).value().as_ref() != saved.map_or("", |c| c.name.as_str())
            || self.endpoint.read(cx).value().as_ref()
                != saved
                    .and_then(|c| c.endpoint.as_ref())
                    .map_or("", Url::as_str)
            || (!self.auto_select
                && self.text.input.read(cx).value().as_ref()
                    != saved
                        .and_then(|c| c.text_model.as_deref())
                        .unwrap_or_default())
            || self.image.input.read(cx).value().as_ref()
                != saved
                    .and_then(|c| c.image_model.as_deref())
                    .unwrap_or_default()
            || match &self.key {
                Key::Keep => false,
                Key::Remove => true,
                Key::Enter(input) => saved.is_some() || input.read(cx).text().len() > 0,
            }
    }

    fn operation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Manager>,
    ) -> ai::Result<Operation> {
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return Err(Error::EmptyName);
        }
        let url = self.endpoint.read(cx).value();
        let endpoint = if url.trim().is_empty() {
            if self.provider.default_endpoint().is_none() {
                return Err(Error::InvalidEndpoint);
            }
            None
        } else {
            Some(Url::parse(url.trim()).map_err(|_| Error::InvalidEndpoint)?)
        };
        let credential = match &self.key {
            Key::Keep => CredentialUpdate::Keep,
            Key::Remove => CredentialUpdate::Remove,
            Key::Enter(input) => {
                let value = input.read(cx).text().to_string();
                if value.trim().is_empty() {
                    return Err(Error::KeyRequired);
                }
                if value.contains(['\n', '\r']) {
                    return Err(Error::InvalidCredential);
                }
                let key = Secret::new(value);
                // Drop the input and its undo history. A failed write requires re-entry.
                self.key = Key::entry(window, cx);
                CredentialUpdate::Replace(key)
            }
        };
        if let Some(original) = &self.original {
            Ok(Operation::Update(
                original.clone(),
                UpdateConnection {
                    name,
                    endpoint,
                    credential,
                    text_model: self.text.update(original.text_model.as_deref(), cx),
                    image_model: self.image.update(original.image_model.as_deref(), cx),
                },
            ))
        } else {
            Ok(Operation::Create(CreateConnection {
                provider: self.provider,
                name,
                endpoint,
                text_model: self.text.value(cx),
                image_model: self.image.value(cx),
                credential: match credential {
                    CredentialUpdate::Replace(key) => Some(key),
                    _ => None,
                },
            }))
        }
    }
}

impl Manager {
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let Page::Edit(form) = &mut self.page else {
            return;
        };
        match form.operation(window, cx) {
            Ok(operation) => self.perform(operation, window, cx),
            Err(error) => {
                self.notice = Some(Notice::Error(error_key(&error)));
                cx.notify();
            }
        }
    }

    pub(super) fn change_key(&mut self, remove: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_test();
        self.notice = None;
        let Page::Edit(form) = &mut self.page else {
            return;
        };
        form.key = if remove {
            Key::Remove
        } else if matches!(form.key, Key::Keep) {
            Key::entry(window, cx)
        } else {
            Key::Keep
        };
        if form.provider.has_local_model_discovery() {
            form.reset_local_models(window, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use gpui_kit::TestAppContext;
    use serde_json::json;
    use strum::IntoEnumIterator as _;

    use super::*;

    #[gpui_kit::test]
    fn ai_form_keeps_saved_keys_out_of_inputs(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(Translations::load(Some("en-US")).unwrap());
        });
        let (manager, cx) = cx.add_window_view(|_, _| Manager::default());
        cx.update(|window, cx| {
            manager.update(cx, |_, cx| {
                check_new_forms(window, cx);
                check_saved_key(window, cx);
                check_image_model(window, cx);
            });
        });
    }

    #[gpui_kit::test]
    fn local_setup_keeps_user_choices_and_cancels_stale_lookups(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(Translations::load(Some("en-US")).unwrap());
        });
        let (manager, cx) = cx.add_window_view(|_, _| Manager::default());
        let provider = Provider::LmStudio;
        let picker = cx.update(|window, cx| {
            manager.update(cx, |manager, cx| {
                let form = Form::new(provider, None, window, cx);
                let picker = form.text.picker.clone().unwrap();
                manager.page = Page::Edit(Box::new(form));
                picker
            })
        });
        cx.update(|_, cx| {
            picker.update(cx, |_, cx| {
                cx.emit(SelectEvent::Confirm(Some(Choice::Manual)));
            });
        });
        cx.update(|window, cx| {
            manager.update(cx, |manager, cx| {
                let Page::Edit(form) = &mut manager.page else {
                    panic!()
                };
                assert!(form.text.manual);
                form.text
                    .input
                    .update(cx, |input, cx| input.set_value("mine", window, cx));
                let stale = form.refresh.start(Load::Cached).unwrap();
                manager.change_key(false, window, cx);
                let Page::Edit(form) = &manager.page else {
                    panic!()
                };
                assert!(stale.is_cancelled());
                assert!(!form.can_discover_locally(cx));
                assert_eq!(form.text.input.read(cx).value(), "mine");
            });
        });
        cx.update(|window, cx| {
            manager.update(cx, |manager, cx| {
                let account = serde_json::from_value(json!({
                    "provider":"llamacpp", "name":"Work", "text_model":"saved",
                    "id":"ef06e4c7-f1c7-41e1-8dff-ab648cb080b4"
                }))
                .unwrap();
                manager.page = Page::Edit(Box::new(Form::new(
                    Provider::LlamaCpp,
                    Some(account),
                    window,
                    cx,
                )));
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let Page::Edit(form) = &manager.read(cx).page else {
                panic!()
            };
            assert_eq!(form.text.input.read(cx).value(), "saved");
            assert!(!form.dirty(cx));
        });
    }

    fn check_new_forms(window: &mut Window, cx: &mut Context<Manager>) {
        for provider in Provider::iter() {
            let mut form = Form::new(provider, None, window, cx);
            assert_eq!(
                form.text.picker.is_some(),
                provider.supports_text_generation()
            );
            assert_eq!(
                form.image.picker.is_some(),
                provider.supports_image_generation()
            );
            assert!(matches!(form.operation(window, cx), Err(Error::EmptyName)));
            form.name
                .update(cx, |input, cx| input.set_value("Work", window, cx));
            if provider.requires_api_key() {
                assert!(matches!(
                    form.operation(window, cx),
                    Err(Error::KeyRequired)
                ));
                let Key::Enter(input) = &form.key else {
                    panic!()
                };
                assert!(input.read(cx).presentation().is_masked());
            } else if provider.default_endpoint().is_none() {
                assert!(matches!(
                    form.operation(window, cx),
                    Err(Error::InvalidEndpoint)
                ));
            } else {
                let Operation::Create(request) = form.operation(window, cx).unwrap() else {
                    panic!()
                };
                assert!(request.credential.is_none());
            }
        }
    }

    fn check_image_model(window: &mut Window, cx: &mut Context<Manager>) {
        let account = serde_json::from_value(json!({
            "provider":"openai", "name":"Work", "text_model":"text", "image_model":"image",
            "id":"ef06e4c7-f1c7-41e1-8dff-ab648cb080b4",
            "secret_id":"9d95a2e8-f37f-47ff-9068-984b363cfbb6"
        }))
        .unwrap();
        let mut form = Form::new(Provider::OpenAi, Some(account), window, cx);
        assert!(!form.dirty(cx));
        assert_eq!(form.image.input.read(cx).value(), "image");
        for value in ["new", ""] {
            form.image
                .input
                .update(cx, |input, cx| input.set_value(value, window, cx));
            assert!(form.dirty(cx));
            let Operation::Update(_, edit) = form.operation(window, cx).unwrap() else {
                panic!()
            };
            assert!(matches!(edit.text_model, ModelUpdate::Keep));
            if value.is_empty() {
                assert!(matches!(edit.image_model, ModelUpdate::Clear));
            } else {
                assert!(matches!(edit.image_model,ModelUpdate::Set(id) if id==value));
            }
        }
    }

    fn check_saved_key(window: &mut Window, cx: &mut Context<Manager>) {
        let account = serde_json::from_value(json!({
            "provider":"ollama", "name":"Work", "text_model":"example",
            "id":"ef06e4c7-f1c7-41e1-8dff-ab648cb080b4",
            "secret_id":"9d95a2e8-f37f-47ff-9068-984b363cfbb6"
        }))
        .unwrap();
        let mut form = Form::new(Provider::Ollama, Some(account), window, cx);
        assert!(form.has_key() && !form.dirty(cx));
        assert!(matches!(form.key, Key::Keep));
        let Operation::Update(_, edit) = form.operation(window, cx).unwrap() else {
            panic!()
        };
        assert!(matches!(edit.credential, CredentialUpdate::Keep));
        assert!(matches!(edit.text_model, ModelUpdate::Keep));

        form.key = Key::entry(window, cx);
        let Key::Enter(input) = &form.key else {
            panic!()
        };
        assert!(input.read(cx).presentation().is_masked());
        assert!(input.read(cx).value().is_empty());
        input.update(cx, |input, cx| input.set_value("test-value", window, cx));
        let Operation::Update(_, edit) = form.operation(window, cx).unwrap() else {
            panic!()
        };
        assert!(
            matches!(edit.credential, CredentialUpdate::Replace(key) if key.expose() == "test-value")
        );
        let Key::Enter(input) = &form.key else {
            panic!()
        };
        assert!(input.read(cx).value().is_empty());
        form.key = Key::Remove;
        let Operation::Update(_, edit) = form.operation(window, cx).unwrap() else {
            panic!()
        };
        assert!(matches!(edit.credential, CredentialUpdate::Remove));
    }
}
