use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

use action_definition::actions::{ACTION_DEFINITIONS, ActionCategory, ActionEffect};
use convert_case::{Case, Casing};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement as _, IntoElement, ParentElement, Render, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window,
    assets::IconName,
    base::StyledExt,
    component::{
        ActiveTheme as _, Icon, amber, blue,
        dock::{BasePanel, Panel, PanelEvent},
        input::{Input, InputEvent, InputState},
        list::ListItem,
        red, slate, teal,
        tree::{Tree, TreeEntry, TreeItem, TreeState},
        violet,
    },
    div,
    prelude::FluentBuilder as _,
};
use icons::common::IconType;
use strum::IntoEnumIterator;

use crate::translations::Translations;

pub struct ActionListPanel {
    state: ActionListState,
    focus: FocusHandle,
}

impl ActionListPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<Translations>(window, |panel, window, cx| {
            let translations = cx.global::<Translations>();
            let query = panel.state.filter.read(cx).value();
            let placeholder = translations.text("editor-action-filter-placeholder");
            let items = action_items(Some(&query), translations);
            panel.state.filter.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx);
            });
            panel.state.tree.update(cx, |tree, cx| {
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
        })
        .detach();

        Self {
            state: ActionListState::new(window, cx),
            focus: cx.focus_handle(),
        }
    }
}

impl Render for ActionListPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .child(ActionList::new(&self.state))
    }
}

impl Focusable for ActionListPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<PanelEvent> for ActionListPanel {}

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
    category_icons: Rc<HashMap<String, Icon>>,
    action_icons: Rc<HashMap<String, (Icon, ActionEffect)>>,
    _filter_subscription: Subscription,
}

impl ActionListState {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        let translations = cx.global::<Translations>();
        let items = action_items(None, translations);
        let placeholder = translations.text("editor-action-filter-placeholder");
        let tree = cx.new(|cx| TreeState::new(cx).items(items));
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));

        let local_tree = tree.clone();
        let filter_subscription = cx.subscribe(&filter, move |input, event, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }

            let query = input.read(cx).value();
            let items = action_items(Some(&query), cx.global::<Translations>());
            local_tree.update(cx, |tree, cx| set_action_items(tree, items, cx));
        });

        let category_icons = Rc::new(
            ActionCategory::iter()
                .map(|category| {
                    (
                        format!("{}", category as u8),
                        category.icon().to_gpui_icon(),
                    )
                })
                .collect::<HashMap<_, _>>(),
        );

        let action_icons = Rc::new(
            ACTION_DEFINITIONS
                .iter()
                .map(|action_definition| {
                    (
                        action_definition.id.to_owned(),
                        (
                            action_definition
                                .icon
                                .to_gpui_icon()
                                .text_color(action_effect_color(action_definition.effect, cx)),
                            action_definition.effect,
                        ),
                    )
                })
                .collect::<HashMap<_, _>>(),
        );

        Self {
            tree,
            filter,
            category_icons,
            action_icons,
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

fn action_items(filter: Option<&str>, translations: &Translations) -> Vec<TreeItem> {
    let filter = filter.map(|filter| filter.trim().to_lowercase().replace('_', " "));
    let mut grouped_actions = BTreeMap::<ActionCategory, Vec<TreeItem>>::new();

    for action in ACTION_DEFINITIONS {
        let label = translations
            .resolve(action.name)
            .map_or_else(|| SharedString::from(action.id), SharedString::from);

        if let Some(filter) = &filter
            && !filter.is_empty()
            && !action.id.to_lowercase().replace('_', " ").contains(filter)
            && !label.to_lowercase().contains(filter)
        {
            continue;
        }

        grouped_actions
            .entry(action.category)
            .or_default()
            .push(TreeItem::new(action.id, label));
    }

    grouped_actions
        .into_iter()
        .map(|(category, actions)| {
            let label = translations
                .resolve(category.name())
                .map_or_else(|| format!("{category:?}").into(), SharedString::from);

            TreeItem::new(format!("{}", category as u8), label)
                .children(actions)
                .expanded(true)
        })
        .collect()
}

#[derive(Clone)]
struct DraggedAction {
    #[expect(dead_code, reason = "Reserved for the script drop handler")]
    id: SharedString,
    icon: Icon,
    label: SharedString,
}

impl Render for DraggedAction {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .h_flex()
            .gap_2()
            .text_sm()
            .child(self.icon.clone())
            .child(self.label.clone())
    }
}

#[derive(IntoElement)]
struct ActionList {
    tree: Tree,
    search: Input,
}

impl ActionList {
    fn new(state: &ActionListState) -> Self {
        let category_icons = state.category_icons.clone();
        let action_icons = state.action_icons.clone();

        let get_action_icon = move |id: &str, cx: &mut App| {
            action_icons.get(id).map_or_else(
                || panic!("action icon: {id}"),
                |(icon, effect)| icon.clone().text_color(action_effect_color(*effect, cx)),
            )
        };

        Self {
            tree: Tree::new(&state.tree, move |_, entry, _, _, cx| {
                let item = entry.item();
                let is_category = entry.is_folder();
                let icons = if is_category {
                    vec![
                        Icon::new(if entry.is_expanded() {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        }),
                        category_icons
                            .get(item.id.as_str())
                            .unwrap_or_else(|| panic!("category icon: {}", item.id))
                            .clone(),
                    ]
                } else {
                    vec![get_action_icon(item.id.as_str(), cx)]
                };

                ListItem::new(item.id.clone())
                    .accessibility_label(item.label.clone())
                    .w_full()
                    .px_2()
                    .text_sm()
                    .when(is_category, |row| row.font_medium())
                    .when(!is_category && !entry.is_disabled(), |row| {
                        row.on_drag(
                            DraggedAction {
                                id: item.id.clone(),
                                icon: get_action_icon(item.id.as_str(), cx),
                                label: item.label.clone(),
                            },
                            |action, _, _, cx| cx.new(|_| action.clone()),
                        )
                    })
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .when(!is_category, |row| row.pl_4())
                            .children(icons.into_iter().map(|icon| icon.size_4()))
                            .child(div().min_w_0().truncate().child(item.label.clone())),
                    )
            }),
            search: Input::new(&state.filter),
        }
    }
}

impl RenderOnce for ActionList {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                self.search
                    .prefix(Icon::new(IconName::Search))
                    .cleanable(true)
                    .flex_shrink_0(),
            )
            .child(self.tree.flex_1().min_h_0())
    }
}

fn action_effect_color(effect: ActionEffect, cx: &App) -> Hsla {
    let shade = if cx.theme().is_dark() { 300 } else { 700 };
    match effect {
        ActionEffect::ReadState => blue(shade),
        ActionEffect::ChangeState => amber(shade),
        ActionEffect::TransformData => teal(shade),
        ActionEffect::ControlFlow => violet(shade),
        ActionEffect::ExternalSystem => slate(shade),
        ActionEffect::Destructive => red(shade),
    }
}

trait ToGpuiIcon {
    fn to_gpui_icon(&self) -> Icon;
}

impl ToGpuiIcon for IconType {
    fn to_gpui_icon(&self) -> Icon {
        Icon::default().path(gpui_icon_path(*self))
    }
}

fn gpui_icon_path(icon: IconType) -> String {
    let name = icon.to_case(Case::Kebab);
    format!("icons/{name}.svg")
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AssetSource as _, assets::AllAssets};

    use super::*;

    #[test]
    fn filters_action_names_case_insensitively() {
        let translations =
            Translations::load(Some("en-US")).expect("load bundled English translations");
        let categories = action_items(Some("  DoUbLe ClIcK "), &translations);
        assert_eq!(categories.len(), 1);
        let category = categories.first().unwrap();
        assert_eq!(category.label.as_str(), "Mouse");
        assert!(category.is_expanded());
        assert_eq!(category.children.len(), 1);
        let action = category.children.first().unwrap();
        assert_eq!(action.id.as_str(), "double_click");
        assert_eq!(action.label.as_str(), "Double-click");
    }

    #[test]
    fn filters_french_actions_by_label_and_id() {
        let translations = Translations::load(Some("fr-FR")).expect("load bundled French");
        for filter in ["double click", "double-clic"] {
            let categories = action_items(Some(filter), &translations);
            assert_eq!(categories.len(), 1);
            let category = categories.first().unwrap();
            assert_eq!(category.label.as_str(), "Souris");
            assert_eq!(category.children.len(), 1);
            let action = category.children.first().unwrap();
            assert_eq!(action.id.as_str(), "double_click");
            assert_eq!(action.label.as_str(), "Double-clic");
        }
    }

    #[test]
    fn empty_filter_restores_all_actions() {
        let translations =
            Translations::load(Some("en-US")).expect("load bundled English translations");
        let categories = action_items(Some("   "), &translations);
        let action_count: usize = categories
            .iter()
            .map(|category| category.children.len())
            .sum();
        assert_eq!(action_count, ACTION_DEFINITIONS.len());
        assert!(action_items(Some("no matching action"), &translations).is_empty());
    }

    #[test]
    fn action_and_category_icons_resolve_from_bundled_assets() {
        let icons = ACTION_DEFINITIONS
            .iter()
            .map(|action| action.icon)
            .chain(ActionCategory::iter().map(|category| category.icon()));
        for icon in icons {
            let path = gpui_icon_path(icon);
            assert!(
                AllAssets.load(&path).is_ok_and(|asset| asset.is_some()),
                "missing icon {icon:?} at {path}"
            );
        }
    }
}
