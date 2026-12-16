use std::rc::Rc;

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, ParentElement as _,
    Styled as _, Window,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Icon, WindowExt as _,
        command::{Command, CommandItem, CommandState},
    },
    div, px,
};

use crate::{
    menubar::{MenuBar, PaletteCommand, command_shortcut},
    translations::Translations,
};

pub struct CommandPalette {
    menu_bar: Entity<MenuBar>,
    editor_focus: FocusHandle,
}

impl CommandPalette {
    pub const fn new(menu_bar: Entity<MenuBar>, editor_focus: FocusHandle) -> Self {
        Self {
            menu_bar,
            editor_focus,
        }
    }

    pub fn open(&self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }

        let commands: Rc<[PaletteCommand]> = self.menu_bar.read(cx).palette_commands(cx).into();
        let editor_focus = self.editor_focus.clone();
        let state = cx.new(|cx| CommandState::new(window, cx));
        let dialog_state = state.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let state = dialog_state.clone();
            let commands = commands.clone();
            let editor_focus = editor_focus.clone();
            dialog
                .width(px(520.))
                .p_0()
                .close_button(false)
                .on_ok(|_, _, _| false)
                .content(move |content, _, cx| {
                    let placeholder = cx
                        .global::<Translations>()
                        .text("editor-command-palette-placeholder");
                    let confirm_commands = commands.clone();
                    let editor_focus = editor_focus.clone();
                    content.child(
                        Command::new(&state)
                            .bordered(false)
                            .max_h(px(352.))
                            .placeholder(placeholder)
                            .items(
                                (0..commands.len())
                                    .map(|row| command_item(commands.clone(), row, cx)),
                            )
                            .empty(|_, _, cx| {
                                div()
                                    .py_6()
                                    .text_center()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(
                                        cx.global::<Translations>()
                                            .text("editor-command-palette-empty"),
                                    )
                            })
                            .on_confirm(move |index, window, cx| {
                                if let Some(command) = confirm_commands
                                    .get(index.row)
                                    .filter(|command| command.is_enabled(cx))
                                {
                                    // The dialog owns focus until it closes. Dispatch on the editor
                                    // so actions such as Settings can open their own dialog.
                                    window.close_dialog(cx);
                                    editor_focus.dispatch_action(
                                        command.action.as_ref(),
                                        window,
                                        cx,
                                    );
                                }
                            }),
                    )
                })
        });
        state.focus_handle(cx).focus(window, cx);
    }
}

fn command_item(commands: Rc<[PaletteCommand]>, row: usize, cx: &App) -> CommandItem {
    let command = &commands[row];
    CommandItem::new()
        .label(command.label.clone())
        .disabled(!command.is_enabled(cx))
        .child(move |window, _| {
            let command = &commands[row];
            div()
                .h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .children(
                    command
                        .icon
                        .map(|icon| Icon::new(icon).size_4().flex_shrink_0()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(command.label.clone()),
                )
                .children(command_shortcut(
                    command.action.as_ref(),
                    command.shortcut_context,
                    window,
                ))
        })
}
