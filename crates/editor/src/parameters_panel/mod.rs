mod action_list;
mod ai_connection;
mod ai_model;
mod array;
mod boolean;
mod branches;
mod codec;
mod decimal;
mod diagnostics;
mod duration;
mod editor;
mod enumeration;
mod field;
mod image_option;
mod integer;
mod label;
mod labelled_branches;
mod list;
mod multiline;
mod path;
mod position;
mod script;
mod section;
mod source_code;
mod text;
mod unsigned_integer;
mod variable;

use std::collections::HashMap;

use action_definition::parameters::ParameterSection;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _,
        dock::{BasePanel, Panel, PanelEvent},
        scroll::ScrollableElement as _,
    },
    div,
    prelude::FluentBuilder as _,
};

use self::{field::Field, section::FieldGrid};
use crate::{
    script_panel::{ScriptPanel, Targets},
    translations::Translations,
};

pub struct ParametersPanel {
    bindings: Vec<gpui_kit::Subscription>,
    script: Entity<ScriptPanel>,
    targets: Option<Targets>,
    fields: Vec<Entity<Field>>,
    expanded: HashMap<(&'static str, ParameterSection), bool>,
    warn_removal: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl ParametersPanel {
    pub fn new(script: Entity<ScriptPanel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut panel = Self {
            bindings: Vec::new(),
            script,
            targets: None,
            fields: Vec::new(),
            expanded: HashMap::new(),
            warn_removal: false,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        };
        panel.bind_window(window, cx);
        panel
    }

    pub(crate) fn bind_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bindings = vec![
            cx.observe_in(&self.script, window, |panel, _, window, cx| {
                panel.refresh(false, window, cx);
            }),
            cx.observe_global_in::<Translations>(window, |panel, window, cx| {
                panel.refresh(true, window, cx);
            }),
        ];
        // Fields subscribe to focus and input events in their host window.
        self.targets = None;
        self.fields.clear();
        self.refresh(false, window, cx);
    }

    fn refresh(&mut self, locale_changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.script.read(cx).parameters(cx) else {
            self.fields.clear();
            self.targets = None;
            self.warn_removal = false;
            cx.notify();
            return;
        };
        self.warn_removal = selection.warn_removal;
        if self.targets.as_ref() == Some(&selection.targets) {
            for (field, data) in self.fields.iter().zip(selection.fields) {
                field.update(cx, |field, cx| {
                    field.refresh(data, selection.labels.clone(), locale_changed, window, cx);
                });
            }
        } else {
            self.scroll.set_offset(gpui_kit::Point::default());
            self.fields = selection
                .fields
                .into_iter()
                .map(|data| {
                    cx.new(|cx| {
                        Field::new(
                            data,
                            field::FieldTarget::Script(
                                self.script.clone(),
                                selection.targets.clone(),
                            ),
                            selection.labels.clone(),
                            window,
                            cx,
                        )
                    })
                })
                .collect();
            self.targets = Some(selection.targets);
        }
        cx.notify();
    }

    pub fn commit(&self, window: &mut Window, cx: &mut App) -> bool {
        self.fields
            .iter()
            .all(|field| field.update(cx, |field, cx| field.commit(window, cx)))
    }
}

impl Render for ParametersPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        let panel = div()
            .id("parameters-panel")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .p_3()
            .text_sm();
        let Some(targets) = &self.targets else {
            return panel
                .flex()
                .justify_center()
                .items_center()
                .text_center()
                .text_color(cx.theme().muted_foreground)
                .child(tr.text(if self.script.read(cx).only_branches_selected(cx) {
                    "editor-param-branches"
                } else {
                    "editor-param-empty"
                }))
                .into_any_element();
        };
        let content = FieldGrid::content(
            &self.fields,
            targets.action,
            &self.expanded,
            |key| {
                cx.listener(move |panel, open: &bool, window, cx| {
                    if !open && !panel.commit(window, cx) {
                        return;
                    }
                    panel.expanded.insert(key, *open);
                    cx.notify();
                })
            },
            window,
            cx,
        );
        panel
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(self.warn_removal, |panel| {
                panel.child(
                    div()
                        .text_color(cx.theme().danger)
                        .mb_2()
                        .child(tr.text("editor-param-no-undo")),
                )
            })
            .child(content)
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}

impl EventEmitter<PanelEvent> for ParametersPanel {}
impl Focusable for ParametersPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl BasePanel for ParametersPanel {
    fn panel_name(&self) -> &'static str {
        "parameters"
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
}
impl Panel for ParametersPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.global::<Translations>().text("editor-panel-parameters")
    }
}
