use action_definition::{
    TranslationKey,
    actions::ActionDefinition,
    parameters::{Parameter, ParameterKind, enumeration::EnumParameterVariant},
};
use gpui_kit::{
    AnyView, App, InteractiveElement as _, IntoElement as _, ParentElement as _, StyleRefinement,
    Styled as _, Window,
    base::StyledExt as _,
    component::{ActiveTheme as _, text::TextView, tooltip::Tooltip},
    div, px,
};
use types::platform::Platforms;

use crate::{platform_badges::PlatformBadges, translations::Translations};

/// Descriptions can mark inline code with backticks, independently of word order.
#[derive(Clone, Copy)]
pub struct DescriptionTooltip {
    description: TranslationKey,
    help: Option<TranslationKey>,
    platforms: Platforms,
    variants: &'static [EnumParameterVariant],
}

impl DescriptionTooltip {
    pub const fn action(action: &ActionDefinition) -> Self {
        Self {
            description: action.description,
            help: None,
            platforms: action.platforms,
            variants: &[],
        }
    }

    pub fn parameter(parameter: &'static Parameter, hint: Option<&'static str>) -> Self {
        Self {
            description: parameter.description,
            help: hint.map(|key| TranslationKey::with_attribute(key, "help")),
            platforms: parameter.platforms,
            variants: match &parameter.kind {
                ParameterKind::Enum(settings) => settings.variants,
                _ => &[],
            },
        }
    }

    pub fn builder(self) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
        move |window, cx| {
            let tr = cx.global::<Translations>();
            let mut description = tr
                .resolve(self.description)
                .unwrap_or_default()
                .into_owned();
            if let Some(help) = self.help.and_then(|key| tr.resolve(key)) {
                description.push(' ');
                description.push_str(&help);
            }
            let variants = self
                .variants
                .iter()
                .filter(|v| !v.platforms.is_unconstrained())
                .collect::<Vec<_>>();
            // A mode and its limited choice can carry the same constraint.
            // Show it once, next to the choice it describes.
            let show_platforms = !self.platforms.is_unconstrained()
                && !variants.iter().any(|v| v.platforms.0 == self.platforms.0);
            let markdown = description.contains('`');
            if markdown || show_platforms || !variants.is_empty() {
                Tooltip::element(move |_, cx| {
                    let theme = cx.theme();
                    let text = if markdown {
                        TextView::markdown("description-tooltip", description.clone())
                            .selectable(false)
                            .scrollable(false)
                            .inline_code_style(
                                StyleRefinement::default()
                                    .px_1()
                                    .py_0p5()
                                    .rounded(theme.radius)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.muted)
                                    .text_color(theme.foreground),
                            )
                            .into_any_element()
                    } else {
                        description.clone().into_any_element()
                    };
                    let mut content = div().v_flex().gap_1().child(text);
                    if show_platforms {
                        content = content.child(PlatformBadges(self.platforms));
                    }
                    let tr = cx.global::<Translations>();
                    content.children(variants.iter().map(|variant| {
                        div()
                            .id(variant.id)
                            .h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(tr.resolve(variant.name).unwrap_or_default().into_owned())
                            .child(PlatformBadges(variant.platforms))
                    }))
                })
            } else {
                Tooltip::new(description)
            }
            .max_w(px(310.))
            .whitespace_normal()
            .build(window, cx)
        }
    }
}
