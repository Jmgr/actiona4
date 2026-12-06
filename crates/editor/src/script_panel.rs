use gpui_kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    base::StyledExt,
    component::{
        dock::{BasePanel, Panel, PanelEvent},
        empty::{Empty, EmptyHeader, EmptyTitle},
    },
    div,
    prelude::FluentBuilder as _,
};

use crate::translations::Translations;

pub struct ScriptPanel {
    document: Option<SharedString>,
    focus: FocusHandle,
}

impl ScriptPanel {
    pub fn new(cx: &App) -> Self {
        Self {
            document: None,
            focus: cx.focus_handle(),
        }
    }
}

impl Render for ScriptPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .track_focus(&self.focus)
            .when_some(self.document.clone(), |view, document| {
                view.child(
                    div()
                        .id("script-preview")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_4()
                        .font_family("monospace")
                        .child(document),
                )
            })
            .when(self.document.is_none(), |view| {
                let message = cx.global::<Translations>().text("editor-script-empty");
                view.child(
                    div()
                        .v_flex()
                        .flex_1()
                        .gap_2()
                        .items_center()
                        .justify_center()
                        .child(
                            Empty::new()
                                .header(EmptyHeader::new().title(EmptyTitle::new().child(message))),
                        ),
                )
            })
    }
}

impl Focusable for ScriptPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<PanelEvent> for ScriptPanel {}

impl BasePanel for ScriptPanel {
    fn panel_name(&self) -> &'static str {
        "script"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for ScriptPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.global::<Translations>().text("editor-panel-script")
    }
}
