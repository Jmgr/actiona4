use action_definition::TranslationKey;
use fluent::FluentArgs;
use gpui_kit::{
    AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, Keystroke, ParentElement as _, Pixels, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    assets::IconName,
    base::{Selectable as _, StyledExt as _},
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        kbd::Kbd,
        scroll::ScrollableElement as _,
    },
    div, point,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    COMMANDS, KeyboardShortcuts, Shortcut, ShortcutCommand, ShortcutScope, is_editor_shortcut,
};
use crate::{
    settings::{EditorSettings, SettingsSaver},
    translations::Translations,
};

const RECORDER_CONTEXT: &str = "ActionaShortcutRecorder";
const BINDING_WIDTH: Pixels = px(144.);
const SCOPE_WIDTH: Pixels = px(118.);

enum DraftKey {
    Waiting,
    Invalid,
    Ready(Box<Shortcut>),
}

struct Draft {
    command: &'static ShortcutCommand,
    key: DraftKey,
    previous_focus: Option<FocusHandle>,
}

#[derive(Default, Eq, PartialEq)]
enum SaveStatus {
    #[default]
    Idle,
    Saving,
    Failed,
}

pub struct ShortcutDialog {
    settings: SettingsSaver<EditorSettings>,
    search: Entity<InputState>,
    scroll: ScrollHandle,
    selected: Option<&'static ShortcutCommand>,
    focus: FocusHandle,
    draft: Option<Draft>,
    save: SaveStatus,
    _keyboard: Subscription,
    _search: Subscription,
}

impl ShortcutDialog {
    pub fn new(
        settings: SettingsSaver<EditorSettings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let search_events =
            cx.subscribe_in(
                &search,
                window,
                |dialog, _, event, window, cx| match event {
                    InputEvent::Change => {
                        dialog.scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } if dialog.save != SaveStatus::Saving => {
                        if let Some(command) = dialog.selected {
                            dialog.record(command, DraftKey::Waiting, window, cx);
                        }
                    }
                    _ => {}
                },
            );
        let focus = cx.focus_handle();
        let recording_focus = focus.clone();
        let window_handle = window.window_handle();
        let dialog = cx.weak_entity();
        let keyboard = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != window_handle
                || !recording_focus.is_focused(window)
                || !event
                    .context_stack
                    .iter()
                    .any(|context| context.contains(RECORDER_CONTEXT))
            {
                return;
            }
            let _ = dialog.update(cx, |dialog, cx| {
                let Some(draft) = dialog.draft.as_mut() else {
                    return;
                };
                let stroke = &event.keystroke;
                if stroke.key == "tab" {
                    return;
                }
                cx.stop_propagation();
                if stroke.key == "escape" {
                    dialog.cancel_draft(window, cx);
                } else if !stroke.is_modifier_key() {
                    draft.key = Shortcut::record(draft.command, stroke, cx)
                        .map_or(DraftKey::Invalid, |key| DraftKey::Ready(Box::new(key)));
                    cx.notify();
                }
            });
        });
        Self {
            settings,
            search,
            scroll: ScrollHandle::new(),
            selected: None,
            focus,
            draft: None,
            save: SaveStatus::default(),
            _keyboard: keyboard,
            _search: search_events,
        }
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }

        self.selected = None;
        let placeholder = cx.global::<Translations>().text("editor-shortcuts-search");
        self.search.update(cx, |search, cx| {
            search.set_placeholder(placeholder, window, cx);
            search.clean(window, cx);
        });
        self.scroll.set_offset(point(px(0.), px(0.)));
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let close_view = view.clone();
            let view = view.clone();
            dialog
                .title(cx.global::<Translations>().text("editor-shortcuts-title"))
                .centered()
                .width(px(640.))
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    close_view.update(cx, |dialog, _| dialog.draft = None);
                })
                .content(move |content, window, _| {
                    let height = (window.viewport_size().height - px(136.)).clamp(px(0.), px(460.));
                    content.h(height).child(view.clone())
                })
        });
        self.search.focus_handle(cx).focus(window, cx);
    }

    fn record(
        &mut self,
        command: &'static ShortcutCommand,
        key: DraftKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.draft = Some(Draft {
            command,
            key,
            previous_focus: window.focused(cx),
        });
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn reset(
        &mut self,
        command: &'static ShortcutCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shortcut) = command.default_shortcut(cx) else {
            self.save(command, None, cx);
            return;
        };
        if cx
            .global::<KeyboardShortcuts>()
            .conflict(command, &shortcut)
            .is_some()
        {
            self.record(command, DraftKey::Ready(Box::new(shortcut)), window, cx);
        } else {
            self.save(command, Some(shortcut), cx);
        }
    }

    fn cancel_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = self.draft.take() {
            if let Some(focus) = draft.previous_focus {
                focus.focus(window, cx);
            }
            cx.notify();
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Draft {
            command,
            key: DraftKey::Ready(shortcut),
            ..
        }) = &self.draft
        else {
            return;
        };
        let (command, shortcut) = (*command, shortcut.as_ref().clone());
        self.cancel_draft(window, cx);
        self.save(command, Some(shortcut), cx);
    }

    fn save(
        &mut self,
        command: &ShortcutCommand,
        shortcut: Option<Shortcut>,
        cx: &mut Context<Self>,
    ) {
        if self.save == SaveStatus::Saving {
            return;
        }
        let shortcuts = cx.global::<KeyboardShortcuts>().changed(command, shortcut);
        let overrides = shortcuts.overrides();
        let save = self.settings.edit(move |settings| {
            settings
                .keyboard_shortcuts
                .retain(|id, _| !is_editor_shortcut(id));
            settings.keyboard_shortcuts.extend(overrides);
        });
        self.save = SaveStatus::Saving;
        cx.notify();
        cx.spawn(async move |dialog, cx| {
            let saved = save.await;
            if saved {
                cx.update(|cx| shortcuts.install(cx));
            }
            let _ = dialog.update(cx, |dialog, cx| {
                dialog.save = if saved {
                    SaveStatus::Idle
                } else {
                    SaveStatus::Failed
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn command_row(
        &self,
        command: &'static ShortcutCommand,
        label: SharedString,
        key: Option<Keystroke>,
        disabled: bool,
        cx: &Context<Self>,
    ) -> Button {
        let tr = cx.global::<Translations>();
        let scope = tr.text(match command.scope {
            ShortcutScope::Editor => "editor-shortcuts-scope-editor",
            ShortcutScope::ScriptPanel => "editor-shortcuts-scope-script",
        });
        let unassigned = key.is_none();
        let binding = key.as_ref().map_or_else(
            || tr.text("editor-shortcuts-unassigned"),
            |key| Kbd::format(key).into(),
        );
        Button::new(command.id())
            .ghost()
            .small()
            .w_full()
            .h(px(34.))
            .px_3()
            .selected(
                self.selected
                    .is_some_and(|selected| selected.id() == command.id()),
            )
            .disabled(disabled)
            .accessibility_label(format!("{label}, {binding}, {scope}"))
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .gap_2()
                    .text_sm()
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(
                        div()
                            .w(BINDING_WIDTH)
                            .flex_shrink_0()
                            .children(key.map(Kbd::new))
                            .when(unassigned, |key| {
                                key.text_color(cx.theme().muted_foreground).child(binding)
                            }),
                    )
                    .child(
                        div()
                            .w(SCOPE_WIDTH)
                            .flex_shrink_0()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(scope),
                    ),
            )
            .on_click(cx.listener(move |dialog, event: &ClickEvent, window, cx| {
                dialog.selected = Some(command);
                if event.is_keyboard() || event.click_count() == 2 {
                    dialog.record(command, DraftKey::Waiting, window, cx);
                } else {
                    cx.notify();
                }
            }))
    }

    fn controls(&self, command: &'static ShortcutCommand, cx: &Context<Self>) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        let shortcuts = cx.global::<KeyboardShortcuts>();
        let saving = self.save == SaveStatus::Saving;

        div()
            .h_flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .child(
                Button::new("reset")
                    .ghost()
                    .small()
                    .label(tr.text("editor-shortcuts-reset"))
                    .disabled(
                        saving || (shortcuts.is_default(command) && !shortcuts.invalid_settings),
                    )
                    .on_click(
                        cx.listener(move |dialog, _, window, cx| dialog.reset(command, window, cx)),
                    ),
            )
            .child(
                Button::new("clear")
                    .ghost()
                    .small()
                    .label(tr.text("editor-shortcuts-clear"))
                    .disabled(saving || shortcuts.get(command).is_none())
                    .on_click(cx.listener(move |dialog, _, _, cx| dialog.save(command, None, cx))),
            )
            .child(
                Button::new("record")
                    .primary()
                    .small()
                    .label(tr.text("editor-shortcuts-change"))
                    .disabled(saving)
                    .on_click(cx.listener(move |dialog, _, window, cx| {
                        dialog.record(command, DraftKey::Waiting, window, cx);
                    })),
            )
    }

    fn recorder(&self, draft: &Draft, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        let conflict = match &draft.key {
            DraftKey::Ready(key) => cx
                .global::<KeyboardShortcuts>()
                .conflict(draft.command, key),
            _ => None,
        };
        let focus = self.focus.clone();
        let border = if focus.is_focused(window) {
            cx.theme().ring
        } else {
            cx.theme().border
        };
        let recorder = div()
            .id("recorder")
            .key_context(RECORDER_CONTEXT)
            .role(Role::Group)
            .aria_label(tr.text("editor-shortcuts-recording"))
            .track_focus(&focus)
            .tab_index(0)
            .on_click(move |_, window, cx| focus.focus(window, cx))
            .h_flex()
            .flex_1()
            .min_w_0()
            .px_2()
            .py_1()
            .border_1()
            .rounded_md()
            .border_color(border);
        let recorder = match &draft.key {
            DraftKey::Waiting => recorder.child(tr.text("editor-shortcuts-recording")),
            DraftKey::Invalid => recorder
                .text_color(cx.theme().danger)
                .child(tr.text("editor-shortcuts-invalid-key")),
            DraftKey::Ready(key) => recorder.child(Kbd::new(key.display_stroke())),
        };

        div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(recorder)
                    .child(
                        Button::new("cancel")
                            .ghost()
                            .small()
                            .label(tr.text("editor-shortcuts-cancel"))
                            .on_click(cx.listener(|dialog, _, window, cx| {
                                dialog.cancel_draft(window, cx);
                            })),
                    )
                    .child(
                        Button::new("confirm")
                            .primary()
                            .small()
                            .label(tr.text(if conflict.is_some() {
                                "editor-shortcuts-reassign"
                            } else {
                                "editor-shortcuts-save"
                            }))
                            .disabled(!matches!(draft.key, DraftKey::Ready(_)))
                            .on_click(
                                cx.listener(|dialog, _, window, cx| dialog.confirm(window, cx)),
                            ),
                    ),
            )
            .when_some(conflict, |view, other| {
                let key = "editor-shortcuts-conflict";
                let command = other.label(tr);
                let args = FluentArgs::from_iter([("command", command.as_str())]);
                let message = tr
                    .resolve_with_args(TranslationKey::new(key), Some(&args))
                    .map_or_else(|| SharedString::from(key), SharedString::from);
                view.child(div().text_sm().text_color(cx.theme().danger).child(message))
            })
    }
}

impl Render for ShortcutDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        let shortcuts = cx.global::<KeyboardShortcuts>();
        let query = self.search.read(cx).value().trim().to_lowercase();
        let rows: Vec<_> = COMMANDS
            .iter()
            .filter_map(|command| {
                let label = command.label(tr);
                let key = shortcuts.get(command).map(Shortcut::display_stroke);
                let matches = label.to_lowercase().contains(&query)
                    || key
                        .as_ref()
                        .is_some_and(|key| Kbd::format(key).to_lowercase().contains(&query));
                matches.then_some((command, label, key))
            })
            .collect();

        self.selected = rows
            .iter()
            .map(|(command, _, _)| *command)
            .find(|command| {
                self.selected
                    .is_some_and(|selected| selected.id() == command.id())
            })
            .or_else(|| rows.first().map(|(command, _, _)| *command));

        let editing = self.draft.is_some();
        let busy = editing || self.save == SaveStatus::Saving;
        let empty = rows.is_empty();
        let scroll = div()
            .id("shortcut-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(
                rows.into_iter()
                    .map(|(command, label, key)| self.command_row(command, label, key, busy, cx)),
            )
            .when(empty, |view| {
                view.child(
                    div()
                        .p_3()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr.text("editor-shortcuts-empty")),
                )
            });

        div()
            .v_flex()
            .size_full()
            .gap_3()
            .child(
                Input::new(&self.search)
                    .prefix(Icon::new(IconName::Search))
                    .cleanable(true)
                    .disabled(editing),
            )
            .when(shortcuts.invalid_settings, |view| {
                view.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(tr.text("editor-shortcuts-invalid-settings")),
                )
            })
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_md()
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                div()
                                    .flex_1()
                                    .child(tr.text("editor-shortcuts-command-column")),
                            )
                            .child(
                                div()
                                    .w(BINDING_WIDTH)
                                    .flex_shrink_0()
                                    .child(tr.text("editor-shortcuts-binding-column")),
                            )
                            .child(
                                div()
                                    .w(SCOPE_WIDTH)
                                    .flex_shrink_0()
                                    .child(tr.text("editor-shortcuts-scope-column")),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_h_0()
                            .child(scroll)
                            .vertical_scrollbar(&self.scroll),
                    ),
            )
            .when(self.save == SaveStatus::Failed, |view| {
                view.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(tr.text("editor-settings-save-failed")),
                )
            })
            .when_some(self.draft.as_ref(), |view, draft| {
                view.child(self.recorder(draft, window, cx))
            })
            .when(!editing, |view| {
                view.children(self.selected.map(|command| self.controls(command, cx)))
            })
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use config::Store;
    use futures::executor::block_on;
    use gpui_kit::{
        Action, Bounds, KeyBinding, TestAppContext, WindowBounds, WindowOptions, size,
        test::TestWindowExt as _,
    };
    use tempfile::tempdir;

    use super::*;
    use crate::{
        editor::{Copy, SaveScript},
        settings::EditorSettingsSaver,
        shortcuts::ShortcutOverrides,
    };

    struct Empty;

    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[gpui_kit::test]
    fn recorder_intercepts_keys_and_applies_the_confirmed_shortcut(cx: &TestAppContext) {
        let directory = tempdir().expect("create isolated settings directory");
        let saver = EditorSettingsSaver::new(
            Store::new(directory.path().to_path_buf(), "editor-settings.toml"),
            Store::new(directory.path().to_path_buf(), "settings.toml"),
        );
        let dispatched = Rc::new(Cell::new(0));
        let (window, dialog) = cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(Translations::load(Some("en-US")).expect("English translations"));
            KeyboardShortcuts::load(&ShortcutOverrides::new(), cx).install(cx);

            let dispatched = dispatched.clone();
            cx.bind_keys([KeyBinding::new("ctrl-o", Copy, None)]);
            cx.on_action(move |_: &Copy, _| dispatched.set(dispatched.get() + 1));

            let mut dialog = None;
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1000.), px(700.)),
                        cx,
                    ))),
                    ..WindowOptions::default()
                },
                cx,
                |window, cx| {
                    dialog =
                        Some(cx.new(|cx| ShortcutDialog::new(saver.editor.clone(), window, cx)));
                    cx.new(|_| Empty)
                },
            )
            .expect("open editor window");
            (window, dialog.expect("create shortcut dialog"))
        });

        cx.update(|cx| {
            window
                .update(cx, |_, window, cx| {
                    dialog.update(cx, |view, cx| view.open(window, cx));
                    window.render_frame(cx);
                    let save_script = SaveScript::name_for_type();
                    let search = dialog.read(cx).search.clone();
                    search.update(cx, |search, cx| search.set_value("save", window, cx));
                    window.render_frame(cx);
                    assert!(window.try_find("editor::OpenScript").is_none());
                    window.click(save_script, cx);
                    window.click("record", cx);
                    window.dispatch_keystroke(Keystroke::parse("ctrl-o").unwrap(), cx);
                    window.render_frame(cx);
                    assert_eq!(dispatched.get(), 0);
                    assert!(window.try_find("confirm").is_some());

                    window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                    window.render_frame(cx);
                    assert!(window.has_active_dialog(cx));
                    window.dispatch_keystroke(Keystroke::parse("ctrl-o").unwrap(), cx);
                    assert_eq!(dispatched.get(), 1);
                    assert!(
                        saver
                            .editor
                            .with(|settings| settings.keyboard_shortcuts.is_empty())
                    );
                    window.click("record", cx);
                    window.dispatch_keystroke(Keystroke::parse("ctrl-alt-s").unwrap(), cx);
                    window.render_frame(cx);
                    window.dispatch_keystroke(Keystroke::parse("tab").unwrap(), cx);
                    assert!(!dialog.read(cx).focus.is_focused(window));
                    window.click("confirm", cx);
                })
                .expect("update the editor window");
        });

        block_on(saver.finish());
        cx.run_until_parked();
        cx.read(|cx| {
            let overrides = cx.global::<KeyboardShortcuts>().overrides();
            assert_eq!(overrides[SaveScript::name_for_type()], "ctrl-alt-s");
            assert_eq!(
                saver
                    .editor
                    .with(|settings| settings.keyboard_shortcuts.clone()),
                overrides
            );
        });
    }
}
