use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window,
    assets::IconName,
    base::StyledExt,
    component::{
        Icon, IndexPath,
        input::{Escape, Input, InputEvent, InputState},
        select::{Select, SelectEvent, SelectItem, SelectState},
    },
    div, px,
};

use super::{ScriptPanel, table::FilterScope};
use crate::translations::Translations;

#[derive(Clone)]
struct ScopeItem {
    scope: FilterScope,
    title: SharedString,
}

impl SelectItem for ScopeItem {
    type Value = FilterScope;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &FilterScope {
        &self.scope
    }
}

fn scope_items(cx: &App) -> Vec<ScopeItem> {
    let translations = cx.global::<Translations>();
    [
        (FilterScope::Everything, "editor-script-filter-everything"),
        (FilterScope::Label, "editor-script-label"),
        (FilterScope::ActionName, "editor-script-filter-name"),
        (FilterScope::Summary, "editor-script-parameters"),
        (FilterScope::Comment, "editor-script-comment"),
    ]
    .into_iter()
    .map(|(scope, key)| ScopeItem {
        scope,
        title: translations.text(key),
    })
    .collect()
}

pub(super) struct FilterBar {
    input: Entity<InputState>,
    scope: Entity<SelectState<Vec<ScopeItem>>>,
}

impl FilterBar {
    pub(super) fn new(window: &mut Window, cx: &mut Context<ScriptPanel>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(
                cx.global::<Translations>()
                    .text("editor-script-filter-placeholder"),
            )
        });
        let scope =
            cx.new(|cx| SelectState::new(scope_items(cx), Some(IndexPath::new(0)), window, cx));
        cx.subscribe(&input, |panel, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                panel.apply_filter(cx);
            }
        })
        .detach();
        cx.subscribe(&scope, |panel, _, _: &SelectEvent<Vec<ScopeItem>>, cx| {
            panel.apply_filter(cx);
        })
        .detach();
        Self { input, scope }
    }

    pub(super) fn update_locale(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| {
            let placeholder = cx
                .global::<Translations>()
                .text("editor-script-filter-placeholder");
            input.set_placeholder(placeholder, window, cx);
        });
        self.scope
            .update(cx, |scope, cx| scope.set_items(scope_items(cx), window, cx));
    }

    pub(super) fn clear(&self, window: &mut Window, cx: &mut App) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }
}

impl ScriptPanel {
    pub fn focus_filter(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.commit_metadata_edit(window, cx) {
            self.filter.input.focus_handle(cx).focus(window, cx);
            self.filter
                .input
                .update(cx, |input, cx| input.select_all(window, cx));
        }
    }

    fn apply_filter(&self, cx: &mut Context<Self>) {
        let query = self.filter.input.read(cx).value();
        let scope = self
            .filter
            .scope
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or_default();
        self.table.update(cx, |table, cx| {
            if table
                .delegate_mut()
                .set_filter(&query, scope, cx.global::<Translations>())
            {
                table.scroll_to_row(0, cx);
            }
        });
    }

    pub(super) fn render_filter(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let translations = cx.global::<Translations>();
        div()
            .id("script-filter-bar")
            .h_flex()
            .w_full()
            .gap_1()
            .flex_shrink_0()
            .capture_any_mouse_down(cx.listener(|panel, _, window, cx| {
                // A failed label validation must stay visible and editable.
                if !panel.commit_metadata_edit(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_action(cx.listener(|panel, _: &Escape, window, cx| {
                        panel.filter.clear(window, cx);
                        panel.apply_filter(cx);
                        panel.table.focus_handle(cx).focus(window, cx);
                        cx.stop_propagation();
                    }))
                    .child(
                        Input::new(&self.filter.input)
                            .id("script-filter")
                            .aria_label(translations.text("editor-script-filter-placeholder"))
                            .prefix(Icon::new(IconName::Search))
                            .cleanable(true),
                    ),
            )
            .child(
                div().w(px(160.)).flex_shrink_0().child(
                    Select::new(&self.filter.scope)
                        .id("script-filter-scope")
                        .accessibility_label(translations.text("editor-script-filter-scope"))
                        .w_full(),
                ),
            )
    }
}
