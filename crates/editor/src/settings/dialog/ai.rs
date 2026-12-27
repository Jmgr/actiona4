use gpui_kit::{
    Context,
    component::{Disableable as _, button::Button, checkbox::Checkbox},
};
use icons::common::IconType;

use super::{Page, Row, SettingsDialog};
use crate::{
    action_icons::to_gpui_icon,
    settings::{AiEnabled, ai, ai_enabled},
    translations::Translations,
};

impl SettingsDialog {
    pub(super) fn ai_page(&self, cx: &Context<Self>) -> Page {
        let tr = cx.global::<Translations>();
        let enabled = ai_enabled(cx);
        let label = tr.text("editor-settings-disable-ai");
        let checkbox = Checkbox::new("settings-disable-ai")
            .accessibility_label(label.clone())
            .checked(!enabled)
            .disabled(self.ai_save.is_saving())
            .on_change(cx.listener(|dialog, &disabled: &bool, _, cx| {
                let enabled = !disabled;
                let save = dialog
                    .settings_saver
                    .common
                    .edit(move |settings| settings.ai_enabled = enabled);
                dialog.observe_save_with(
                    save,
                    |dialog| &mut dialog.ai_save,
                    move |cx| {
                        cx.update(|cx| {
                            cx.set_global(AiEnabled(enabled));
                            cx.refresh_windows();
                        });
                    },
                    cx,
                );
            }));
        let mut rows =
            vec![Row::new(label, checkbox).description(tr.text("editor-settings-disable-ai-help"))];
        if enabled {
            let button = Button::new("manage-ai-connections")
                .label(tr.text("editor-ai-manage"))
                .outline()
                .disabled(self.ai_save.is_saving())
                .on_click(|_, window, cx| ai::open(window, cx));
            rows.push(
                Row::new(tr.text("editor-ai-connections"), button)
                    .description(tr.text("editor-ai-connections-help")),
            );
        }
        Page {
            id: "editor-settings-ai",
            icon: to_gpui_icon(IconType::Sparkles),
            rows,
        }
    }
}
