use action_definition::actions::{ActionDefinition, ActionEffect};
use convert_case::{Case, Casing};
use gpui_kit::{
    App, Hsla, Styled as _,
    component::{ActiveTheme as _, Icon, amber, blue, lime, red, slate, teal, violet},
};
use icons::common::IconType;

pub fn create_action_icon(definition: &ActionDefinition, cx: &App) -> Icon {
    to_gpui_icon(definition.icon).text_color(resolve_action_effect_color(definition, cx))
}

pub fn create_branch_icon(cx: &App) -> Icon {
    to_gpui_icon(IconType::CornerDownRight).text_color(cx.theme().muted_foreground)
}

fn resolve_action_effect_color(definition: &ActionDefinition, cx: &App) -> Hsla {
    let shade = if cx.theme().is_dark() { 300 } else { 700 };

    if definition.is_waitable {
        return lime(shade);
    }

    match definition.effect {
        ActionEffect::ReadState => blue(shade),
        ActionEffect::ChangeState => amber(shade),
        ActionEffect::TransformData => teal(shade),
        ActionEffect::ControlFlow => violet(shade),
        ActionEffect::ExternalSystem => slate(shade),
        ActionEffect::Destructive => red(shade),
    }
}

pub fn to_gpui_icon(icon: IconType) -> Icon {
    Icon::default().path(format_gpui_icon_path(icon))
}

fn format_gpui_icon_path(icon: IconType) -> String {
    let name = icon.to_case(Case::Kebab);
    format!("icons/{name}.svg")
}

#[cfg(test)]
mod tests {
    use action_definition::actions::{ACTION_DEFINITIONS, ActionCategory};
    use gpui_kit::{AssetSource as _, assets::AllAssets};
    use strum::IntoEnumIterator;

    use super::*;

    #[test]
    fn action_and_category_icons_resolve_from_bundled_assets() {
        let icons = ACTION_DEFINITIONS
            .iter()
            .map(|action| action.icon)
            .chain(ActionCategory::iter().map(|category| category.icon()))
            .chain([IconType::CornerDownRight]);
        for icon in icons {
            let path = format_gpui_icon_path(icon);
            assert!(
                AllAssets.load(&path).is_ok_and(|asset| asset.is_some()),
                "missing icon {icon:?} at {path}"
            );
        }
    }
}
