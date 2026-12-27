use std::{collections::HashMap, rc::Rc};

use action_definition::actions::{ACTION_DEFINITIONS, ActionCategory, ActionDefinition};
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement, Pixels, Point, Render,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window,
    assets::IconName,
    base::StyledExt,
    component::{
        ActiveTheme as _, Icon,
        input::{Input, InputState},
        list::ListItem,
        tree::{Tree, TreeEntry, TreeState},
    },
    div,
    prelude::FluentBuilder as _,
};
use strum::IntoEnumIterator;

use super::{ActionActivated, ActionListPanel, items::category_id};
use crate::{
    action_drag_preview::place_action_drag_preview,
    action_icons::{create_action_icon, to_gpui_icon},
    description_tooltip::DescriptionTooltip,
};

#[derive(Clone)]
pub struct DraggedAction {
    pub definition: &'static ActionDefinition,
    icon: Icon,
    label: SharedString,
}

struct NewActionDragPreview {
    offset: Point<Pixels>,
    action: DraggedAction,
}

impl Render for NewActionDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let preview = div()
            .h_flex()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(self.action.icon.clone().size_4())
            .child(self.action.label.clone())
            .child(Icon::new(IconName::Plus).size_4());
        place_action_drag_preview(preview, self.offset, true)
    }
}

#[derive(IntoElement)]
pub(super) struct ActionList {
    tree: Tree,
    search: Input,
}

impl ActionList {
    pub(super) fn new(
        tree: &Entity<TreeState>,
        filter: &Entity<InputState>,
        icons: Rc<ActionListIcons>,
        panel: WeakEntity<ActionListPanel>,
    ) -> Self {
        Self {
            tree: Tree::new(tree, move |index, entry, _, _, cx| {
                render_row(entry, &icons, &panel, cx)
                    .when(index % 2 == 1, |row| row.bg(cx.theme().tokens.list_even))
            }),
            search: Input::new(filter).id("action-filter"),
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

fn render_row(
    entry: &TreeEntry,
    icons: &ActionListIcons,
    panel: &WeakEntity<ActionListPanel>,
    cx: &App,
) -> ListItem {
    let item = entry.item();
    let is_category = entry.is_folder();
    let definition = (!is_category).then(|| icons.get_action_definition(item.id.as_str()));
    let chevron = is_category.then(|| {
        Icon::new(if entry.is_expanded() {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
    });
    let icon = if let Some(definition) = definition {
        create_action_icon(definition, cx)
    } else {
        icons
            .categories
            .get(item.id.as_str())
            .unwrap_or_else(|| panic!("category icon: {}", item.id))
            .clone()
    };

    ListItem::new(item.id.clone())
        .accessibility_label(item.label.clone())
        .w_full()
        .px_2()
        .text_sm()
        .when(is_category, |row| row.font_medium())
        .when_some(definition, |row, definition| {
            row.tooltip(DescriptionTooltip::action(definition).builder())
        })
        .when_some(
            definition.filter(|_| !entry.is_disabled()),
            |row, definition| {
                let panel = panel.clone();
                row.on_drag(
                    DraggedAction {
                        definition,
                        icon: icon.clone(),
                        label: item.label.clone(),
                    },
                    |action, offset, _, cx| {
                        cx.new(|_| NewActionDragPreview {
                            offset,
                            action: action.clone(),
                        })
                    },
                )
                .on_click(move |event, _, cx| {
                    if event.click_count() == 2 {
                        let _ = panel.update(cx, |_, cx| cx.emit(ActionActivated(definition)));
                    }
                })
            },
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .when(!is_category, |row| row.pl_4())
                .children(chevron.into_iter().chain([icon]).map(|icon| icon.size_4()))
                .child(div().min_w_0().truncate().child(item.label.clone())),
        )
}

pub(super) struct ActionListIcons {
    categories: HashMap<String, Icon>,
    actions: HashMap<&'static str, &'static ActionDefinition>,
}

impl ActionListIcons {
    pub(super) fn new() -> Self {
        let categories = ActionCategory::iter()
            .map(|category| (category_id(category), to_gpui_icon(category.icon())))
            .collect();
        let actions = ACTION_DEFINITIONS
            .iter()
            .map(|action| (action.id, action))
            .collect();

        Self {
            categories,
            actions,
        }
    }

    fn get_action_definition(&self, id: &str) -> &'static ActionDefinition {
        self.actions
            .get(id)
            .copied()
            .unwrap_or_else(|| panic!("action definition: {id}"))
    }
}
