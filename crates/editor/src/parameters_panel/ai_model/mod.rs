use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use ai::{ConnectionRef, ConnectionSelection, ConnectionTarget};
use async_compat::Compat;
use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, Focusable as _, ParentElement as _, SharedString,
    Window,
    component::{
        Sizable as _,
        input::{Input, InputGroup, InputGroupButton},
        select::{SearchableVec, SelectEvent},
    },
};
use serde_json::Value;

use super::{
    Field, codec,
    editor::{LineInput, ParameterEditor},
};
use crate::{
    model_picker::{self, Choice, Choices, Load, Refresh},
    settings::{ai::ConnectionsChanged, ai_enabled},
    translations::Translations,
};

#[derive(Default)]
struct State {
    choices: Choices,
    refresh: Refresh,
    open: bool,
    pending: bool,
}

struct Binding {
    kind: model_picker::Kind,
    target: ConnectionTarget,
    picker: model_picker::Picker,
    input: LineInput,
    manual: Cell<bool>,
    state: RefCell<State>,
}

pub(super) struct ModelEditor(Rc<Binding>);

impl ModelEditor {
    pub fn new(
        target: ConnectionTarget,
        kind: model_picker::Kind,
        input: LineInput,
        window: &mut Window,
        cx: &mut Context<Field>,
    ) -> Self {
        let picker = model_picker::new(window, cx);
        let binding = Rc::new(Binding {
            target,
            kind,
            picker,
            input,
            manual: Cell::new(false),
            state: RefCell::default(),
        });
        let weak = Rc::downgrade(&binding);
        cx.subscribe_in(
            &binding.picker,
            window,
            move |field, _, event, window, cx| {
                let Some(view) = weak.upgrade() else {
                    return;
                };
                if field.data.disabled || field.scripting || !ai_enabled(cx) {
                    return;
                }
                match event {
                    SelectEvent::Confirm(Some(Choice::Default)) => {
                        field.choose(Value::Null, window, cx);
                    }
                    SelectEvent::Confirm(Some(Choice::Model(provider, id))) => {
                        // Keep a local-only scope. A provider default could target a remote server.
                        if matches!(view.target, ConnectionTarget::Automatic { .. })
                            && !model_picker::uses_server(&view.target)
                        {
                            // Pin the provider in the same undo step. The account stays portable.
                            let target = ConnectionRef {
                                provider: *provider,
                                selection: ConnectionSelection::Any,
                            };
                            let connection =
                                serde_json::to_value(target).expect("serializable target");
                            let model = codec::encode(field.data.parameter, id.clone().into());
                            field.apply_edits(
                                model,
                                &[("connection", &connection)],
                                None,
                                window,
                                cx,
                            );
                        } else {
                            field.choose(id.clone().into(), window, cx);
                        }
                    }
                    SelectEvent::Confirm(Some(Choice::Manual)) => {
                        view.manual.set(true);
                        view.input.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    }
                    SelectEvent::Confirm(None) => {}
                }
            },
        )
        .detach();
        // Select exposes the search list's focus handle while its menu is open.
        // Leave the active search and highlighted row alone until dismissal.
        let closed = binding.picker.focus_handle(cx);
        let weak = Rc::downgrade(&binding);
        cx.observe_in(&binding.picker, window, move |field, picker, window, cx| {
            let Some(view) = weak.upgrade() else { return };
            let open = picker.focus_handle(cx) != closed;
            let mut state = view.state.borrow_mut();
            if state.open == open {
                return;
            }
            state.open = open;
            if open && !field.data.disabled && !field.scripting && ai_enabled(cx) {
                if matches!(state.refresh, Refresh::Idle) && !state.choices.fresh() {
                    drop(state);
                    view.load(Load::IfStale, window, cx);
                }
            } else if state.pending {
                state.pending = false;
                drop(state);
                view.select(field.literal.as_ref(), window, cx);
            }
        })
        .detach();
        let weak = Rc::downgrade(&binding);
        cx.observe_global_in::<ConnectionsChanged>(window, move |_, window, cx| {
            if let Some(view) = weak.upgrade()
                && ai_enabled(cx)
            {
                view.load(Load::Cached, window, cx);
            }
        })
        .detach();
        binding.load(Load::Cached, window, cx);
        Self(binding)
    }
}

impl Binding {
    fn load(self: &Rc<Self>, load: Load, window: &Window, cx: &Context<Field>) {
        let Some(token) = self.state.borrow_mut().refresh.start(load) else {
            return;
        };
        let current = token.clone();
        let view = Rc::downgrade(self);
        let target = self.target.clone();
        let kind = self.kind;
        let task = cx.background_spawn(async move {
            Compat::new(token.run_until_cancelled(Box::pin(Choices::load(kind, &target, load))))
                .await
        });
        cx.spawn_in(window, async move |field, cx| {
            let Some(result) = task.await else { return };
            if current.is_cancelled() {
                return;
            }
            let Some(view) = view.upgrade() else {
                return;
            };
            let _ = field.update_in(cx, |field, window, cx| {
                let mut state = view.state.borrow_mut();
                let Ok(choices) = result else {
                    state.refresh = Refresh::Failed;
                    cx.notify();
                    return;
                };
                state.refresh = Refresh::Idle;
                state.choices = choices;
                // The user may have opened the menu while the local file was loading.
                let refresh = state.open && load == Load::Cached && !state.choices.fresh();
                let defer = state.open && load != Load::Cached;
                state.pending = defer;
                drop(state);
                if !defer {
                    view.select(field.literal.as_ref(), window, cx);
                }
                if refresh && ai_enabled(cx) {
                    view.load(Load::IfStale, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select(&self, value: Option<&Value>, window: &mut Window, cx: &mut App) {
        let state = self.state.borrow();
        let groups = state
            .choices
            .action_groups(self.kind, cx.global::<Translations>());
        let view_provider = state.choices.server_provider();
        drop(state);
        let choice = value.and_then(|v| {
            let Some(id) = v.as_str() else {
                return Some(Choice::Default);
            };
            let provider = match &self.target {
                ConnectionTarget::Provider(account) => account.provider,
                ConnectionTarget::Automatic { .. } => view_provider?,
            };
            Some(Choice::Model(provider, id.to_owned()))
        });
        self.picker.update(cx, |picker, cx| {
            picker.set_items(SearchableVec::new(groups), window, cx);
            if let Some(choice) = choice {
                picker.set_selected_value(&choice, window, cx);
            } else {
                picker.set_selected_index(None, window, cx);
            }
        });
    }
}

impl ParameterEditor for ModelEditor {
    fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        Some(if self.0.manual.get() {
            self.0.input.focus_handle(cx)
        } else {
            self.0.picker.focus_handle(cx)
        })
    }

    fn reset(
        &mut self,
        value: Option<&Value>,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            input.set_value(
                value.and_then(Value::as_str).unwrap_or_default().to_owned(),
                window,
                cx,
            );
        });
        self.0.select(value, window, cx);
    }

    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let view = self.0.clone();
        let tr = cx.global::<Translations>();
        if view.manual.get() {
            let title = tr.text("editor-ai-browse");
            return group
                .input(Input::new(&view.input).aria_label(field.name(cx)))
                .addon(
                    Field::end_addon("browse").child(
                        InputGroupButton::new("browse-models")
                            .label("▾")
                            .tooltip(title.clone())
                            .accessibility_label(title)
                            .on_click(cx.listener(move |field, _, window, cx| {
                                if field.commit(window, cx) {
                                    view.manual.set(false);
                                    view.select(field.literal.as_ref(), window, cx);
                                    view.picker.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                }
                            })),
                    ),
                );
        }
        // Keep the literal visible even if the cache expired or the script was moved.
        let placeholder = field
            .literal
            .as_ref()
            .and_then(Value::as_str)
            .map_or_else(|| field.placeholder(cx), |s| s.to_owned().into());
        let select = model_picker::select(&view.picker, tr)
            .appearance(false)
            .small()
            .placeholder(placeholder)
            .accessibility_label(field.name(cx))
            .disabled(field.data.disabled);
        let group = group.addon(Field::value_addon().child(select));
        let (icon, hint) = if model_picker::uses_server(&view.target) {
            view.state.borrow().refresh.server_button()
        } else if view.kind == model_picker::Kind::Image
            && match &view.target {
                ConnectionTarget::Provider(account) => account.provider == ai::Provider::OpenAi,
                ConnectionTarget::Automatic { .. } => true,
            }
        {
            view.state.borrow().refresh.image_button()
        } else {
            view.state.borrow().refresh.button()
        };
        group.addon(
            Field::end_addon("refresh").child(
                InputGroupButton::new("models-refresh")
                    .label(icon)
                    .tooltip(tr.text(hint))
                    .accessibility_label(tr.text(hint))
                    .on_click(cx.listener(move |field, _, window, cx| {
                        if !field.data.disabled && ai_enabled(cx) {
                            view.load(Load::Force, window, cx);
                            cx.notify();
                        }
                    })),
            ),
        )
    }
}
