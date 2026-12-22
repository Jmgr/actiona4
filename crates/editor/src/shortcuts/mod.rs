pub mod dialog;

use std::collections::BTreeMap;

use action_definition::TranslationKey;
use gpui_kit::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, KeybindingKeystroke, Keystroke,
    Modifiers, SharedString,
};

use crate::{
    editor::{
        About, Copy, Cut, DeleteAction, DisableAll, DisableSelection, Duplicate, EnableAll,
        EnableSelection, Execute, FocusScriptFilter, Help, InvertEnabled, InvertSelection,
        MoveDown, MoveUp, NewScript, OpenCommandPalette, OpenScript, Paste, Quit, Redo, SaveScript,
        SaveScriptAs, SelectAll, SelectNone, Settings, StopExecution, ToggleEnabled, Undo,
    },
    script_panel::ScriptPanel,
    translations::Translations,
};

pub const EDITOR_CONTEXT: &str = "ActionaEditor";

pub type ShortcutOverrides = BTreeMap<String, String>;

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ShortcutScope {
    Editor,
    ScriptPanel,
}

impl ShortcutScope {
    const fn predicate(self) -> &'static str {
        match self {
            // Match at the table's depth so a reassigned script shortcut still works there.
            Self::Editor => "ActionaEditor || (ScriptPanel > DataTable)",
            Self::ScriptPanel => ScriptPanel::SHORTCUT_CONTEXT,
        }
    }
}

pub struct ShortcutCommand {
    id: fn() -> &'static str,
    action: fn() -> Box<dyn Action>,
    label: &'static str,
    default: &'static str,
    pub scope: ShortcutScope,
}

impl ShortcutCommand {
    const fn new<A: Action + Default>(
        label: &'static str,
        default: &'static str,
        scope: ShortcutScope,
    ) -> Self {
        Self {
            id: A::name_for_type,
            action: || Box::new(A::default()),
            label,
            default,
            scope,
        }
    }

    pub(crate) fn action(&self) -> Box<dyn Action> {
        (self.action)()
    }

    pub fn id(&self) -> &'static str {
        (self.id)()
    }

    pub fn label(&self, translations: &Translations) -> SharedString {
        translations
            .resolve(TranslationKey::with_attribute(self.label, "label"))
            .map_or_else(|| self.label.into(), SharedString::from)
    }

    pub fn default_shortcut(&self, cx: &App) -> Option<Shortcut> {
        (!self.default.is_empty())
            .then(|| Shortcut::load(self, self.default, cx).expect("valid default editor shortcut"))
    }
}

use ShortcutScope::{Editor, ScriptPanel as ScriptScope};

pub static COMMANDS: &[ShortcutCommand] = &[
    ShortcutCommand::new::<Execute>("editor-menu-script-run", "f5", Editor),
    ShortcutCommand::new::<StopExecution>("editor-menu-script-stop", "shift-f5", Editor),
    ShortcutCommand::new::<NewScript>("editor-menu-file-new", "ctrl-n", Editor),
    ShortcutCommand::new::<OpenScript>("editor-menu-file-open", "ctrl-o", Editor),
    ShortcutCommand::new::<SaveScript>("editor-menu-file-save", "ctrl-s", Editor),
    ShortcutCommand::new::<SaveScriptAs>("editor-menu-file-save-as", "ctrl-shift-s", Editor),
    ShortcutCommand::new::<Quit>("editor-menu-file-quit", "ctrl-q", Editor),
    ShortcutCommand::new::<Settings>("editor-menu-tools-settings", "ctrl-,", Editor),
    ShortcutCommand::new::<OpenCommandPalette>(
        "editor-menu-tools-command-palette",
        "ctrl-shift-p",
        Editor,
    ),
    ShortcutCommand::new::<Help>("editor-menu-help-help", "f1", Editor),
    ShortcutCommand::new::<About>("editor-menu-help-about", "", Editor),
    ShortcutCommand::new::<Undo>("editor-menu-edit-undo", "ctrl-z", ScriptScope),
    ShortcutCommand::new::<Redo>("editor-menu-edit-redo", "ctrl-y", ScriptScope),
    ShortcutCommand::new::<Cut>("editor-menu-edit-cut", "ctrl-x", ScriptScope),
    ShortcutCommand::new::<Copy>("editor-menu-edit-copy", "ctrl-c", ScriptScope),
    ShortcutCommand::new::<Paste>("editor-menu-edit-paste", "ctrl-v", ScriptScope),
    ShortcutCommand::new::<ToggleEnabled>("editor-menu-edit-toggle-enabled", "ctrl-e", ScriptScope),
    ShortcutCommand::new::<EnableSelection>(
        "editor-menu-edit-enable-selection",
        "ctrl-shift-e",
        ScriptScope,
    ),
    ShortcutCommand::new::<DisableSelection>(
        "editor-menu-edit-disable-selection",
        "ctrl-shift-d",
        ScriptScope,
    ),
    ShortcutCommand::new::<InvertEnabled>(
        "editor-menu-edit-invert-enabled",
        "ctrl-alt-e",
        ScriptScope,
    ),
    ShortcutCommand::new::<EnableAll>("editor-menu-edit-enable-all", "", ScriptScope),
    ShortcutCommand::new::<DisableAll>("editor-menu-edit-disable-all", "", ScriptScope),
    ShortcutCommand::new::<Duplicate>("editor-menu-edit-duplicate", "ctrl-d", ScriptScope),
    ShortcutCommand::new::<FocusScriptFilter>("editor-menu-edit-filter", "ctrl-f", ScriptScope),
    ShortcutCommand::new::<SelectAll>("editor-menu-edit-select-all", "ctrl-a", ScriptScope),
    ShortcutCommand::new::<SelectNone>("editor-menu-edit-select-none", "ctrl-shift-a", ScriptScope),
    ShortcutCommand::new::<InvertSelection>(
        "editor-menu-edit-invert-selection",
        "ctrl-i",
        ScriptScope,
    ),
    ShortcutCommand::new::<DeleteAction>("editor-menu-edit-delete-action", "delete", ScriptScope),
    ShortcutCommand::new::<MoveUp>("editor-menu-edit-move-up", "pageup", ScriptScope),
    ShortcutCommand::new::<MoveDown>("editor-menu-edit-move-down", "pagedown", ScriptScope),
];

#[derive(Clone)]
pub struct Shortcut {
    source: String,
    binding: KeyBinding,
}

impl Shortcut {
    fn load(command: &ShortcutCommand, source: &str, cx: &App) -> Option<Self> {
        let source = source.trim();
        if source.split_whitespace().count() != 1 {
            return None;
        }
        let os = cx.platform_info().os;
        let stroke = Keystroke::parse_with_os(source, os).ok()?;
        if stroke.key_char.is_some() || !is_allowed(&stroke) {
            return None;
        }

        let source = stroke.unparse(os);
        let predicate = KeyBindingContextPredicate::parse(command.scope.predicate())
            .expect("valid editor shortcut context");
        let binding = KeyBinding::load(
            &source,
            command.action(),
            Some(predicate.into()),
            false,
            None,
            cx,
        )
        .ok()?;
        Some(Self { source, binding })
    }

    pub fn record(command: &ShortcutCommand, stroke: &Keystroke, cx: &App) -> Option<Self> {
        Self::load(command, &stroke.unparse(cx.platform_info().os), cx)
    }

    fn stroke(&self) -> &KeybindingKeystroke {
        &self.binding.keystrokes()[0]
    }

    pub fn display_stroke(&self) -> Keystroke {
        let stroke = self.stroke();
        Keystroke {
            modifiers: *stroke.modifiers(),
            key: stroke.key().to_owned(),
            key_char: None,
        }
    }
}

fn is_allowed(stroke: &Keystroke) -> bool {
    let key = stroke.key.as_str();
    let modifiers = stroke.modifiers;
    let single_character = key.chars().count() == 1;
    let printable = single_character || key == "space";
    let has_shortcut_modifier =
        modifiers.control || modifiers.alt || modifiers.platform || modifiers.function;

    let menu_key = (key == "f10" && modifiers == Modifiers::default())
        || (modifiers == Modifiers::alt()
            && single_character
            && key.starts_with(char::is_alphabetic));
    !(stroke.is_modifier_key()
        || matches!(key, "escape" | "tab")
        || menu_key
        || (printable && !has_shortcut_modifier))
}

#[derive(Clone)]
pub struct KeyboardShortcuts {
    entries: BTreeMap<&'static str, Option<Shortcut>>,
    pub invalid_settings: bool,
}

impl Global for KeyboardShortcuts {}

impl KeyboardShortcuts {
    pub fn load(overrides: &ShortcutOverrides, cx: &App) -> Self {
        if let Some(shortcuts) = Self::try_load(overrides, cx) {
            return shortcuts;
        }
        Self {
            entries: COMMANDS
                .iter()
                .map(|command| (command.id(), command.default_shortcut(cx)))
                .collect(),
            invalid_settings: true,
        }
    }

    fn try_load(overrides: &ShortcutOverrides, cx: &App) -> Option<Self> {
        let mut shortcuts = Self {
            entries: BTreeMap::new(),
            invalid_settings: false,
        };
        for command in COMMANDS {
            let shortcut = match overrides.get(command.id()) {
                None => command.default_shortcut(cx),
                Some(source) if source.is_empty() => None,
                Some(source) => Some(Shortcut::load(command, source, cx)?),
            };
            if let Some(shortcut) = &shortcut
                && shortcuts.conflict(command, shortcut).is_some()
            {
                return None;
            }
            shortcuts.entries.insert(command.id(), shortcut);
        }
        Some(shortcuts)
    }

    pub fn get(&self, command: &ShortcutCommand) -> Option<&Shortcut> {
        self.entries.get(command.id()).and_then(Option::as_ref)
    }

    pub fn conflict(
        &self,
        command: &ShortcutCommand,
        candidate: &Shortcut,
    ) -> Option<&'static ShortcutCommand> {
        // Every pair of editor and script scopes overlaps when the script panel has focus.
        COMMANDS.iter().find(|other| {
            other.id() != command.id()
                && self
                    .get(other)
                    .is_some_and(|shortcut| shortcut.stroke().inner() == candidate.stroke().inner())
        })
    }

    pub fn changed(&self, command: &ShortcutCommand, shortcut: Option<Shortcut>) -> Self {
        let mut entries = self.entries.clone();
        if let Some(conflict) = shortcut
            .as_ref()
            .and_then(|key| self.conflict(command, key))
        {
            entries.insert(conflict.id(), None);
        }
        entries.insert(command.id(), shortcut);
        Self {
            entries,
            invalid_settings: false,
        }
    }

    pub fn is_default(&self, command: &ShortcutCommand) -> bool {
        self.get(command)
            .map_or("", |shortcut| shortcut.source.as_str())
            == command.default
    }

    pub fn overrides(&self) -> ShortcutOverrides {
        COMMANDS
            .iter()
            .filter(|command| !self.is_default(command))
            .map(|command| {
                let source = self
                    .get(command)
                    .map_or_else(String::new, |shortcut| shortcut.source.clone());
                (command.id().to_owned(), source)
            })
            .collect()
    }

    pub fn install(self, cx: &mut App) {
        let mut bindings = cx
            .key_bindings()
            .borrow()
            .bindings()
            .filter(|binding| !is_editor_shortcut(binding.action().name()))
            .cloned()
            .collect::<Vec<_>>();
        bindings.extend(
            COMMANDS
                .iter()
                .filter_map(|command| self.get(command))
                .map(|shortcut| shortcut.binding.clone()),
        );

        cx.clear_key_bindings();
        cx.bind_keys(bindings);
        cx.set_global(self);
    }
}

pub fn is_editor_shortcut(id: &str) -> bool {
    COMMANDS.iter().any(|command| command.id() == id)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{
        KeyContext, TestAppContext,
        base::{actions::SelectPageUp, input::Copy},
    };

    use super::*;

    fn command<A: Action>() -> &'static ShortcutCommand {
        COMMANDS
            .iter()
            .find(|command| command.id() == A::name_for_type())
            .expect("listed shortcut command")
    }

    fn actions(keys: &str, contexts: &[&str], cx: &App) -> Vec<&'static str> {
        let stroke = Keystroke::parse_with_os(keys, cx.platform_info().os).expect("valid key");
        let contexts: Vec<_> = contexts
            .iter()
            .map(|context| KeyContext::parse(context).expect("valid context"))
            .collect();
        cx.key_bindings()
            .borrow()
            .bindings_for_input(&[stroke], &contexts)
            .0
            .iter()
            .map(|binding| binding.action().name())
            .collect()
    }

    #[gpui_kit::test]
    fn help_shortcut_can_be_reassigned(cx: &TestAppContext) {
        cx.update(|cx| {
            let overrides =
                ShortcutOverrides::from([(Help::name_for_type().to_owned(), "f2".to_owned())]);
            KeyboardShortcuts::load(&overrides, cx).install(cx);
            assert!(actions("f1", &[EDITOR_CONTEXT], cx).is_empty());
            assert_eq!(
                actions("f2", &[EDITOR_CONTEXT], cx),
                [Help::name_for_type()]
            );
        });
    }

    #[gpui_kit::test]
    fn replacing_shortcuts_preserves_table_and_input_bindings(cx: &TestAppContext) {
        cx.update(|cx| {
            cx.bind_keys([
                KeyBinding::new("pageup", SelectPageUp, Some("DataTable")),
                KeyBinding::new("ctrl-c", Copy, Some("Input")),
            ]);
            let defaults = KeyboardShortcuts::load(&ShortcutOverrides::new(), cx);
            assert!(defaults.overrides().is_empty());
            defaults.install(cx);

            let table = [EDITOR_CONTEXT, ScriptPanel::KEY_CONTEXT, "DataTable"];
            assert_eq!(actions("pageup", &table, cx)[0], MoveUp::name_for_type());
            assert!(actions("pageup", &[EDITOR_CONTEXT], cx).is_empty());

            let move_up = command::<MoveUp>();
            let replacement = Shortcut::load(move_up, "ctrl-c", cx).expect("valid replacement");
            let shortcuts = cx
                .global::<KeyboardShortcuts>()
                .changed(move_up, Some(replacement));
            let persisted = shortcuts.overrides();
            shortcuts.install(cx);
            assert_eq!(
                actions("pageup", &table, cx),
                [SelectPageUp::name_for_type()]
            );
            assert_eq!(actions("ctrl-c", &table, cx), [MoveUp::name_for_type()]);
            let input = [
                EDITOR_CONTEXT,
                ScriptPanel::KEY_CONTEXT,
                "DataTable",
                "Input",
            ];
            assert_eq!(actions("ctrl-c", &input, cx), [Copy::name_for_type()]);

            KeyboardShortcuts::load(&persisted, cx).install(cx);
            assert_eq!(actions("ctrl-c", &table, cx), [MoveUp::name_for_type()]);
            cx.global::<KeyboardShortcuts>()
                .changed(move_up, None)
                .install(cx);
            assert!(actions("ctrl-c", &table, cx).is_empty());
            assert_eq!(actions("ctrl-c", &input, cx), [Copy::name_for_type()]);

            let save_script = command::<SaveScript>();
            let page_up = Shortcut::load(save_script, "pageup", cx).expect("valid replacement");
            cx.global::<KeyboardShortcuts>()
                .changed(save_script, Some(page_up))
                .install(cx);
            assert_eq!(
                actions("pageup", &table, cx)[0],
                SaveScript::name_for_type()
            );
            assert_eq!(
                actions("pageup", &[EDITOR_CONTEXT], cx),
                [SaveScript::name_for_type()]
            );
        });
    }

    #[gpui_kit::test]
    fn enabled_state_shortcuts_are_scoped_and_global_commands_reset_to_unbound(
        cx: &TestAppContext,
    ) {
        cx.update(|cx| {
            let defaults = KeyboardShortcuts::load(&ShortcutOverrides::new(), cx);
            defaults.clone().install(cx);
            let table = [EDITOR_CONTEXT, ScriptPanel::KEY_CONTEXT, "DataTable"];
            for (key, action) in [
                ("ctrl-e", ToggleEnabled::name_for_type()),
                ("ctrl-shift-e", EnableSelection::name_for_type()),
                ("ctrl-shift-d", DisableSelection::name_for_type()),
                ("ctrl-alt-e", InvertEnabled::name_for_type()),
            ] {
                assert_eq!(actions(key, &table, cx), [action]);
                assert!(actions(key, &[EDITOR_CONTEXT], cx).is_empty());
            }
            for command in [command::<EnableAll>(), command::<DisableAll>()] {
                assert!(defaults.get(command).is_none());
                let assigned =
                    defaults.changed(command, Shortcut::load(command, "ctrl-shift-g", cx));
                let loaded = KeyboardShortcuts::load(&assigned.overrides(), cx);
                assert!(loaded.get(command).is_some());
                let reset = loaded.changed(command, command.default_shortcut(cx));
                assert!(reset.overrides().is_empty());
            }
        });
    }

    #[gpui_kit::test]
    fn resetting_reassigns_a_conflicting_shortcut(cx: &TestAppContext) {
        cx.update(|cx| {
            let save = command::<SaveScript>();
            let move_up = command::<MoveUp>();
            let shortcuts = KeyboardShortcuts::load(
                &ShortcutOverrides::from([
                    (save.id().into(), String::new()),
                    (move_up.id().into(), "CTRL-s".into()),
                ]),
                cx,
            );
            assert!(shortcuts.get(save).is_none());
            let default = save.default_shortcut(cx).unwrap();
            assert_eq!(
                shortcuts.conflict(save, &default).map(ShortcutCommand::id),
                Some(move_up.id())
            );
            let reassigned = shortcuts.changed(save, Some(default));
            assert!(reassigned.is_default(save));
            assert!(reassigned.get(move_up).is_none());
            assert_eq!(
                reassigned.overrides(),
                ShortcutOverrides::from([(move_up.id().into(), String::new())])
            );
        });
    }

    #[gpui_kit::test]
    fn invalid_or_conflicting_overrides_fall_back_to_defaults(cx: &TestAppContext) {
        cx.update(|cx| {
            let save = command::<SaveScript>();
            for invalid in ["ctrl-x ctrl-s", "shift", "escape", "s", "alt-f", "ctrl-o"] {
                let shortcuts = KeyboardShortcuts::load(
                    &ShortcutOverrides::from([(save.id().into(), invalid.into())]),
                    cx,
                );
                assert!(shortcuts.invalid_settings, "accepted {invalid}");
                assert!(shortcuts.overrides().is_empty());
            }

            let shortcuts = KeyboardShortcuts::load(
                &ShortcutOverrides::from([("other::Command".into(), "bad key".into())]),
                cx,
            );
            assert!(!shortcuts.invalid_settings);
            assert!(shortcuts.overrides().is_empty());
        });
    }
}
