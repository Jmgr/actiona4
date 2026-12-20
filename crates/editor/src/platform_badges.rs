use action_definition::TranslationKey;
use fluent::FluentArgs;
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::{ColorName, Sizable as _, tag::Tag},
    div,
};
use types::platform::{PlatformKind, Platforms};

use crate::translations::Translations;

#[derive(IntoElement)]
pub struct PlatformBadges(pub Platforms);

impl PlatformBadges {
    fn statuses(&self) -> Vec<(PlatformKind, bool)> {
        use PlatformKind::{Linux, Wayland, Windows, X11};

        if self.0.is_unconstrained() {
            return Vec::new();
        }
        let x11 = self.0.is_supported(&[Linux, X11]);
        let wayland = self.0.is_supported(&[Linux, Wayland]);
        let mut statuses = vec![
            (Windows, self.0.is_supported(&[Windows])),
            (Linux, x11 || wayland),
        ];
        // Like the API docs, only distinguish display sessions when support differs.
        if x11 != wayland {
            statuses.push((if x11 { Wayland } else { X11 }, false));
        }
        statuses
    }
}

impl RenderOnce for PlatformBadges {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        div()
            .flex()
            .gap_1()
            .flex_shrink_0()
            .children(self.statuses().into_iter().map(|(platform, supported)| {
                let (key, mark, color) = if supported {
                    ("editor-platform-supported", "✓", ColorName::Green)
                } else {
                    ("editor-platform-unsupported", "✕", ColorName::Red)
                };
                let args = FluentArgs::from_iter([("platform", platform.to_string())]);
                let label = tr
                    .resolve_with_args(TranslationKey::new(key), Some(&args))
                    .unwrap_or_default();
                div()
                    .id(SharedString::from(format!("platform-{platform}")))
                    .test_support()
                    .role(Role::Label)
                    .aria_label(label.into_owned())
                    .child(
                        Tag::color(color)
                            .small()
                            .text_xs()
                            .rounded_full()
                            .child(format!("{mark} {platform}")),
                    )
            }))
    }
}

#[cfg(test)]
mod tests {
    use types::platform::{
        PlatformConstraint::{Not, Only},
        PlatformKind::{Linux, Wayland, Windows, X11},
    };

    use super::*;

    #[test]
    fn badges_describe_targets_independently_of_the_editors_platform() {
        assert!(PlatformBadges(Platforms::ALL).statuses().is_empty());
        assert_eq!(
            PlatformBadges(Platforms(&[Only(Linux)])).statuses(),
            [(Windows, false), (Linux, true)]
        );
        assert_eq!(
            PlatformBadges(Platforms(&[Only(Windows)])).statuses(),
            [(Windows, true), (Linux, false)]
        );
        assert_eq!(
            PlatformBadges(Platforms(&[Not(Wayland)])).statuses(),
            [(Windows, true), (Linux, true), (Wayland, false)]
        );
        assert_eq!(
            PlatformBadges(Platforms(&[Only(X11)])).statuses(),
            [(Windows, false), (Linux, true), (Wayland, false)]
        );
    }
}
