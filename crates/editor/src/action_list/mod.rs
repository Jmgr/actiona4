mod items;
mod view;

use std::rc::Rc;

use action_definition::actions::ActionDefinition;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement, Render, Styled, Subscription, Window,
    component::{
        dock::{BasePanel, Panel, PanelEvent},
        input::{InputEvent, InputState},
        tree::{TreeEntry, TreeItem, TreeState},
    },
    div,
};

pub use self::view::DraggedAction;
use self::{
    items::action_items,
    view::{ActionList, ActionListIcons},
};
use crate::{
    settings::{AiEnabled, ai_enabled},
    translations::Translations,
};

pub struct ActionActivated(pub &'static ActionDefinition);

pub struct ActionListPanel {
    state: ActionListState,
    focus: FocusHandle,
}

impl ActionListPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<Translations>(window, Self::refresh)
            .detach();
        cx.observe_global_in::<AiEnabled>(window, Self::refresh)
            .detach();

        Self {
            state: ActionListState::new(window, cx),
            focus: cx.focus_handle(),
        }
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let translations = cx.global::<Translations>();
        let query = self.state.filter.read(cx).value();
        let placeholder = translations.text("editor-action-filter-placeholder");
        let items = action_items(Some(&query), translations, ai_enabled(cx));
        self.state.filter.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
        self.state.tree.update(cx, |tree, cx| {
            let items = items
                .into_iter()
                .map(|item| {
                    let expanded = tree
                        .index_of(&item.id)
                        .and_then(|index| tree.entry(index))
                        .is_none_or(TreeEntry::is_expanded);
                    item.expanded(expanded)
                })
                .collect();
            set_action_items(tree, items, cx);
        });
    }
}

impl Render for ActionListPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .child(ActionList::new(
                &self.state.tree,
                &self.state.filter,
                self.state.icons.clone(),
                cx.weak_entity(),
            ))
    }
}

impl Focusable for ActionListPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<PanelEvent> for ActionListPanel {}
impl EventEmitter<ActionActivated> for ActionListPanel {}

impl BasePanel for ActionListPanel {
    fn panel_name(&self) -> &'static str {
        "action-list"
    }
}

impl Panel for ActionListPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.global::<Translations>().text("editor-panel-actions")
    }
}

struct ActionListState {
    tree: Entity<TreeState>,
    filter: Entity<InputState>,
    icons: Rc<ActionListIcons>,
    _filter_subscription: Subscription,
}

impl ActionListState {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        let translations = cx.global::<Translations>();
        let items = action_items(None, translations, ai_enabled(cx));
        let placeholder = translations.text("editor-action-filter-placeholder");
        let tree = cx.new(|cx| TreeState::new(cx).items(items));
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));

        let local_tree = tree.clone();
        let filter_subscription = cx.subscribe(&filter, move |input, event, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }

            let query = input.read(cx).value();
            let items = action_items(Some(&query), cx.global::<Translations>(), ai_enabled(cx));
            local_tree.update(cx, |tree, cx| set_action_items(tree, items, cx));
        });

        Self {
            tree,
            filter,
            icons: Rc::new(ActionListIcons::new()),
            _filter_subscription: filter_subscription,
        }
    }
}

fn set_action_items(tree: &mut TreeState, items: Vec<TreeItem>, cx: &mut Context<TreeState>) {
    let selected_id = tree.selected_item().map(|item| item.id.clone());
    tree.set_items(items, cx);
    if let Some(index) = selected_id.and_then(|id| tree.index_of(&id)) {
        tree.set_selected_index(Some(index), cx);
    }
}

#[cfg(test)]
pub fn search_actions(cx: &mut gpui_kit::VisualTestContext, query: &str) {
    use gpui_kit::test::TestWindowExt as _;

    cx.update(|window, cx| {
        window.click("action-filter", cx);
        window.input(query, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}
