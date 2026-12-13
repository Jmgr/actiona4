use std::{collections::HashMap, rc::Rc};

use action_definition::actions::{ACTION_DEFINITIONS, ActionCategory, ActionEffect};
use convert_case::{Case, Casing};
use gpui_kit::{
    App, AppContext as _, Context, Entity, Hsla, IntoElement, ParentElement, Render, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window,
    assets::IconName,
    base::StyledExt,
    component::{
        ActiveTheme as _, Icon, amber, blue,
        input::{Input, InputState},
        list::ListItem,
        red, slate, teal,
        tree::{Tree, TreeEntry, TreeState},
        violet,
    },
    div,
    prelude::FluentBuilder as _,
};
use icons::common::IconType;
use strum::IntoEnumIterator;

use super::items::category_id;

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
pub(super) struct ActionList {
    tree: Tree,
    search: Input,
}

impl ActionList {
    pub(super) fn new(
        tree: &Entity<TreeState>,
        filter: &Entity<InputState>,
        icons: Rc<ActionListIcons>,
    ) -> Self {
        Self {
            tree: Tree::new(tree, move |_, entry, _, _, cx| {
                render_row(entry, &icons, cx)
            }),
            search: Input::new(filter),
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

fn render_row(entry: &TreeEntry, icons: &ActionListIcons, cx: &App) -> ListItem {
    let item = entry.item();
    let is_category = entry.is_folder();
    let chevron = is_category.then(|| {
        Icon::new(if entry.is_expanded() {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
    });
    let icon = if is_category {
        icons
            .categories
            .get(item.id.as_str())
            .unwrap_or_else(|| panic!("category icon: {}", item.id))
            .clone()
    } else {
        icons.action_icon(item.id.as_str(), cx)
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
                    icon: icon.clone(),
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
                .children(chevron.into_iter().chain([icon]).map(|icon| icon.size_4()))
                .child(div().min_w_0().truncate().child(item.label.clone())),
        )
}

pub(super) struct ActionListIcons {
    categories: HashMap<String, Icon>,
    actions: HashMap<&'static str, (Icon, ActionEffect)>,
}

impl ActionListIcons {
    pub(super) fn new() -> Self {
        let categories = ActionCategory::iter()
            .map(|category| (category_id(category), category.icon().to_gpui_icon()))
            .collect();
        let actions = ACTION_DEFINITIONS
            .iter()
            .map(|action| (action.id, (action.icon.to_gpui_icon(), action.effect)))
            .collect();

        Self {
            categories,
            actions,
        }
    }

    fn action_icon(&self, id: &str, cx: &App) -> Icon {
        let (icon, effect) = self
            .actions
            .get(id)
            .unwrap_or_else(|| panic!("action icon: {id}"));
        icon.clone().text_color(action_effect_color(*effect, cx))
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
