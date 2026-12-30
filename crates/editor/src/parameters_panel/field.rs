use std::rc::Rc;

use action_definition::{
    actions::ActionInstance,
    parameters::{ParameterKind, array::Array},
};
use gpui_kit::{
    Anchor, App, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window,
    base::input::{Escape, InputEvent},
    component::{
        ActiveTheme as _, Sizable as _,
        input::{InputGroup, InputGroupAddon, InputGroupAddonAlignment, InputGroupButton},
        menu::{DropdownMenu, PopupMenuItem},
    },
    div,
};
use serde_json::Value;

use super::{
    codec,
    diagnostics::{self, Issue},
    editor::ParameterEditor,
    source_code::SourceCodeEditor,
};
use crate::{
    script_panel::{FieldValue, ScriptPanel, Targets},
    settings::AiEnabled,
    translations::Translations,
};

pub(super) enum FieldTarget {
    Script(Entity<ScriptPanel>, Targets),
    Input(Entity<ActionInstance>),
}

impl FieldTarget {
    fn apply(
        &self,
        edits: &[(&'static str, &Value)],
        origins: Option<&[Option<usize>]>,
        cx: &mut App,
    ) -> bool {
        match self {
            Self::Script(script, targets) => script.update(cx, |script, cx| {
                script.edit_parameters(targets, edits, origins, cx)
            }),
            Self::Input(input) => input.update(cx, |action, cx| {
                let Ok(mut json) = serde_json::to_value(&*action) else {
                    return false;
                };
                for &(key, value) in edits {
                    json[key] = value.clone();
                }
                let Ok(updated) = serde_json::from_value(json) else {
                    return false;
                };
                *action = updated;
                cx.notify();
                true
            }),
        }
    }
}

pub(super) struct Field {
    pub data: FieldValue,
    pub(super) target: FieldTarget,
    pub(super) editor: Box<dyn ParameterEditor>,
    expression: Option<SourceCodeEditor>,
    pub group: FocusHandle,
    pub mode_focus: FocusHandle,
    pub menu_open: bool,
    pub expanded: bool,
    pub scripting: bool,
    pub(super) literal: Option<Value>,
    dirty: bool,
    error: Option<Issue>,
    hovered: bool,
}

impl Field {
    pub fn new(
        data: FieldValue,
        target: FieldTarget,
        labels: Rc<[String]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = <dyn ParameterEditor>::new(&data, labels.clone(), window, cx);
        cx.observe_global_in::<AiEnabled>(window, move |field, window, cx| {
            // A mixed selection can acquire a common model connection after the field is created.
            if field.data.model_connection.is_some()
                || matches!(field.data.parameter.kind, ParameterKind::AiConnection(_))
            {
                field.editor = <dyn ParameterEditor>::new(&field.data, labels.clone(), window, cx);
                field
                    .editor
                    .reset(field.literal.as_ref(), field.placeholder(cx), window, cx);
                cx.notify();
            }
        })
        .detach();
        let expression = data
            .parameter
            .scriptable
            .then(|| SourceCodeEditor::new(window, cx));
        let group = cx.focus_handle();
        cx.on_focus_out(&group, window, |field, _, window, cx| {
            if !field.menu_open && !field.expanded {
                field.commit(window, cx);
            }
            cx.notify();
        })
        .detach();
        cx.on_focus_in(&group, window, |_, _, cx| cx.notify())
            .detach();
        let mut field = Self {
            data,
            target,
            editor,
            expression,
            group,
            mode_focus: cx.focus_handle(),
            menu_open: false,
            expanded: false,
            scripting: false,
            literal: None,
            dirty: false,
            error: None,
            hovered: false,
        };
        field.reset(window, cx);
        field
    }

    pub fn name(&self, cx: &App) -> SharedString {
        let p = self.data.parameter;
        cx.global::<Translations>()
            .resolve(p.name)
            .map_or_else(|| p.id.into(), SharedString::from)
    }

    pub fn refresh(
        &mut self,
        data: FieldValue,
        labels: Rc<[String]>,
        locale_changed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let connection_changed = self.data.model_connection != data.model_connection
            || self.data.generation_kind != data.generation_kind;
        if connection_changed {
            self.editor = <dyn ParameterEditor>::new(&data, labels.clone(), window, cx);
        }
        let changed = connection_changed
            || self.data.value != data.value
            || self.data.disabled != data.disabled
            || self.data.all_script != data.all_script;
        self.data = data;
        self.editor.refresh(labels, locale_changed, window, cx);
        if changed || (locale_changed && !self.dirty) {
            self.reset(window, cx);
        }
        cx.notify();
    }

    pub(super) fn placeholder(&self, cx: &App) -> SharedString {
        let tr = cx.global::<Translations>();
        if self.data.value.is_none() {
            return tr.text("editor-param-mixed");
        }
        tr.parameter_placeholder(self.data.parameter)
            .or_else(|| self.editor.hint().map(|key| tr.text(key)))
            .unwrap_or_default()
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dirty = false;
        self.error = None;
        let p = self.data.parameter;
        self.scripting = self.data.all_script;
        self.literal = self.data.value.as_ref().and_then(|v| {
            codec::literal(p, v)
                .or_else(|| {
                    // Keep the original typed rows in this field while previewing
                    // their generated code, even if a focus change commits it.
                    if matches!(p.kind, ParameterKind::Array(_)) {
                        self.literal.take()
                    } else {
                        None
                    }
                })
                .or_else(|| codec::literal(p, &self.data.default))
        });
        let placeholder = self.placeholder(cx);
        self.editor
            .reset(self.literal.as_ref(), placeholder, window, cx);
        if let Some(expression) = &mut self.expression {
            let source = self.data.value.as_ref().and_then(|v| v.get("source"));
            let hint = if self.data.value.is_none() {
                cx.global::<Translations>().text("editor-param-mixed")
            } else {
                cx.global::<Translations>()
                    .text("editor-param-expression-hint")
            };
            expression.reset(source, hint, window, cx);
        }
        cx.notify();
    }

    pub(super) fn on_input(
        &mut self,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.dirty = true;
                self.error = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                self.commit(window, cx);
            }
            _ => {}
        }
    }

    pub fn toggle_mode(&mut self, scripting: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(expression) = &self.expression else {
            return;
        };
        if self.data.disabled || self.scripting == scripting {
            return;
        }
        let array = matches!(self.data.parameter.kind, ParameterKind::Array(_));
        if array && let Some(literal) = &mut self.literal {
            let items: Array = serde_json::from_value(literal.clone()).expect("stored array");
            let generated = items.expression();
            if scripting {
                expression.input.update(cx, |input, cx| {
                    input.set_value(generated, window, cx);
                });
            } else if expression.input.read(cx).value().as_str() != generated {
                // Arbitrary code cannot be converted back to typed rows.
                *literal = Value::Array(Vec::new());
            }
        }
        self.scripting = scripting;
        self.error = None;
        // A mixed list needs an explicit replacement before it can be committed.
        self.dirty = self.data.value.is_some()
            || (!array
                && (self.scripting != self.data.all_script
                    || if scripting {
                        !expression.input.read(cx).value().is_empty()
                    } else {
                        self.literal.is_some()
                    }));
        self.focus(window, cx);
        cx.notify();
    }

    pub(super) fn active_editor(&self) -> &dyn ParameterEditor {
        if self.scripting
            && let Some(expression) = &self.expression
        {
            expression
        } else {
            self.editor.as_ref()
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        let handle = self
            .active_editor()
            .focus_handle(cx)
            .unwrap_or_else(|| self.mode_focus.clone());
        handle.focus(window, cx);
    }

    pub fn choose(&mut self, literal: Value, window: &mut Window, cx: &mut Context<Self>) {
        if self.data.disabled {
            return;
        }
        self.apply(codec::encode(self.data.parameter, literal), window, cx);
    }

    fn draft(&self, cx: &App) -> Result<Value, Issue> {
        let p = self.data.parameter;
        if let Some(input) = self.active_editor().code_input() {
            return Ok(codec::expression(p, &input.read(cx).value()));
        }
        let literal = match &self.literal {
            Some(value) if codec::is_unset(p, value) => Value::Null,
            Some(value) => self.editor.draft(value, &p.kind, cx)?,
            None => return Err(codec::Invalid::Format("editor-param-required").into()),
        };
        if let Some(native) = self.data.schema_requires_object
            && let Some(text) = literal.as_str()
            && let Some(issue) = diagnostics::schema(text, native)
        {
            return Err(issue);
        }
        Ok(codec::encode(p, literal))
    }

    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.expanded {
            return false;
        }
        if !self.dirty {
            return true;
        }
        match self.draft(cx) {
            Ok(value) => self.apply(value, window, cx),
            Err(error) => {
                self.focus(window, cx);
                if let Some(input) = self.active_editor().multiline_input() {
                    error.reveal(input, cx);
                }
                self.error = Some(error);
                cx.notify();
                false
            }
        }
    }

    pub(super) fn apply(
        &mut self,
        value: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.apply_with_origins(value, None, window, cx)
    }

    pub(super) fn apply_with_origins(
        &mut self,
        value: Value,
        origins: Option<&[Option<usize>]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.apply_edits(value, &[], origins, window, cx)
    }

    pub(super) fn apply_edits(
        &mut self,
        value: Value,
        extra: &[(&'static str, &Value)],
        origins: Option<&[Option<usize>]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = self.data.value.as_ref() != Some(&value) || !extra.is_empty();
        let mut edits = vec![(self.data.parameter.id, &value)];
        edits.extend_from_slice(extra);
        if (origins.is_some() || changed) && !self.target.apply(&edits, origins, cx) {
            self.error = Some(codec::Invalid::Format("editor-script-edit-failed").into());
            self.focus(window, cx);
            cx.notify();
            return false;
        }
        self.data.all_script = value["mode"] == "script";
        self.data.value = Some(value);
        self.reset(window, cx);
        true
    }

    pub(super) fn value_addon() -> InputGroupAddon {
        InputGroupAddon::new("value-addon")
            .align(InputGroupAddonAlignment::InlineStart)
            .flex_1()
            .min_w_0()
            .h_full()
            .p_0()
    }

    pub(super) fn end_addon(id: &'static str) -> InputGroupAddon {
        InputGroupAddon::new(id)
            .align(InputGroupAddonAlignment::InlineEnd)
            .p_0()
    }

    pub(super) fn suggestions(
        id: &'static str,
        title: &'static str,
        cx: &Context<Self>,
        items: impl Fn(&Translations) -> Vec<(SharedString, Value)> + 'static,
    ) -> InputGroupAddon {
        let owner = cx.weak_entity();
        let title = cx.global::<Translations>().text(title);
        let button = InputGroupButton::new(id)
            .dropdown_caret(true)
            .tooltip(title.clone())
            .accessibility_label(title)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                items(cx.global::<Translations>()).into_iter().fold(
                    menu.scrollable(true),
                    |menu, (label, value)| {
                        let owner = owner.clone();
                        menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            let _ = owner.update(cx, |field, cx| {
                                field.choose(value.clone(), window, cx);
                            });
                        }))
                    },
                )
            })
            .on_open_change(cx.listener(|field, open: &bool, _, _| field.menu_open = *open));
        Self::end_addon("suggestions-addon").child(button)
    }

    fn control(&self, window: &Window, cx: &Context<Self>) -> InputGroup {
        let p = self.data.parameter;
        let name = self.name(cx);
        let tr = cx.global::<Translations>();
        let disabled = self.data.disabled;
        // InputGroup animates the background but switches opacity immediately.
        // Keep separate transition state so enabling a field can't flash its disabled fill.
        let mut group = InputGroup::new(if disabled {
            "disabled-control"
        } else {
            "control"
        })
        .w_full()
        .small()
        .disabled(disabled)
        .invalid(self.error.is_some())
        .aria_label(name);
        let active = self.active_editor();
        let code = active.code_input();
        if self.error.is_none()
            && code.is_some_and(|input| input.focus_handle(cx).is_focused(window))
        {
            group = group.border_color(cx.theme().ring);
        }
        group = active.control(group, self, window, cx);
        if !self.scripting
            && p.optional
            && !disabled
            && !self.literal.as_ref().is_some_and(|v| codec::is_unset(p, v))
        {
            let unset = tr.text("editor-param-clear");
            group = group.addon(
                Self::end_addon("clear-addon").child(
                    InputGroupButton::new("clear")
                        .label("×")
                        .tooltip(unset.clone())
                        .accessibility_label(unset)
                        .on_click(cx.listener(|field, _, window, cx| {
                            field.choose(Value::Null, window, cx);
                        })),
                ),
            );
        }
        if !disabled && (code.is_some() || active.multiline_input().is_some()) {
            let expand = tr.text("editor-param-expand");
            group = group.addon(
                Self::end_addon("expand-addon").child(
                    InputGroupButton::new("expand")
                        .label("…")
                        .tooltip(expand.clone())
                        .accessibility_label(expand)
                        .on_click(
                            cx.listener(|field, _, window, cx| field.expand(None, window, cx)),
                        ),
                ),
            );
        }
        if p.scriptable && !disabled {
            group = group.addon(Self::end_addon("mode-addon").child(self.mode_picker(cx)));
        }
        group
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show = self.hovered || self.group.contains_focused(window, cx);
        div()
            .id(self.data.parameter.id)
            .test_support()
            .track_focus(&self.group)
            .relative()
            .w_full()
            .min_w_0()
            .child(self.control(window, cx))
            .children(self.error.as_ref().and_then(|issue| {
                let input = self.active_editor().multiline_input()?;
                (!issue.range.is_empty())
                    .then(|| diagnostics::underline(input.clone(), issue.range.clone()))
            }))
            .on_mouse_down_out(
                cx.listener(|field, _: &gpui_kit::MouseDownEvent, window, cx| {
                    // Flush before the target handles the click. A popup belongs to this field
                    // even though GPUI paints it outside the row.
                    if field.dirty
                        && !field.menu_open
                        && !field.expanded
                        && !field.commit(window, cx)
                        // The dialog validates selection changes and Apply itself.
                        // Leave Cancel and removal available for an invalid draft.
                        && matches!(field.target, FieldTarget::Script(..))
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }),
            )
            .on_hover(cx.listener(|field, hovered: &bool, _, cx| {
                field.hovered = *hovered;
                cx.notify();
            }))
            .capture_action(cx.listener(|field, _: &Escape, window, cx| {
                field.reset(window, cx);
                cx.stop_propagation();
            }))
            .children(
                self.error.iter().filter(|_| show).map(|issue| {
                    Self::error_popup(issue.error.message(cx.global::<Translations>()))
                }),
            )
    }
}
