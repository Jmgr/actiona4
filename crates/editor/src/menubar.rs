use std::{ops::Range, rc::Rc};

use action_definition::TranslationKey;
use gpui_kit::{
    Action, App, AppContext as _, ClickEvent, Context, DismissEvent, Entity, FocusHandle,
    Focusable as _, HighlightStyle, InputPreference, InteractiveElement as _, IntoElement,
    KeystrokeEvent, Modifiers, MouseButton, ParentElement as _, Render, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, Subscription,
    UnderlineStyle, Window, anchored,
    assets::IconName,
    base::{
        Selectable,
        actions::{SelectLeft, SelectRight},
    },
    component::{
        ActiveTheme as _, Disableable as _, Sizable, WindowExt as _,
        button::{Button, ButtonVariants},
        kbd::Kbd,
        menu::{PopupMenu, PopupMenuItem},
        separator::Separator,
        toolbar::{Toolbar, ToolbarGroup},
    },
    deferred, div,
    prelude::FluentBuilder,
    px, rems,
};

use crate::{shortcuts::EDITOR_CONTEXT, translations::Translations};

fn menu_label(message: &'static str, translations: &Translations) -> SharedString {
    translations
        .resolve(TranslationKey::with_attribute(message, "label"))
        .map_or_else(|| message.into(), SharedString::from)
}

#[derive(Clone)]
struct MnemonicLabel {
    text: SharedString,
    mnemonic: Option<Range<usize>>,
}

impl MnemonicLabel {
    fn new(text: SharedString, access_key: Option<&str>) -> Self {
        let mnemonic = access_key.and_then(|key| {
            let mut chars = key.trim().chars();
            let (Some(key), None) = (chars.next(), chars.next()) else {
                return None;
            };

            text.char_indices().find_map(|(start, character)| {
                character
                    .to_lowercase()
                    .eq(key.to_lowercase())
                    .then_some(start..start + character.len_utf8())
            })
        });
        Self { text, mnemonic }
    }

    fn localized(message: &'static str, translations: &Translations) -> Self {
        let access_key = translations.resolve(TranslationKey::with_attribute(message, "accesskey"));
        Self::new(menu_label(message, translations), access_key.as_deref())
    }

    fn resolve(&self, dynamic_label: Option<&CommandLabel>, cx: &App) -> Self {
        dynamic_label.and_then(|resolve| resolve(cx)).map_or_else(
            || self.clone(),
            |text| Self::new(text, self.mnemonic_text()),
        )
    }

    fn mnemonic_text(&self) -> Option<&str> {
        self.text.get(self.mnemonic.clone()?)
    }

    fn matches_mnemonic(&self, key: &str) -> bool {
        self.mnemonic_text().is_some_and(|mnemonic| {
            mnemonic
                .chars()
                .flat_map(char::to_lowercase)
                .eq(key.chars().flat_map(char::to_lowercase))
        })
    }

    fn render(&self, show_mnemonic: bool) -> StyledText {
        StyledText::new(self.text.clone()).with_highlights(
            self.mnemonic
                .clone()
                .filter(|_| show_mnemonic)
                .map(|range| {
                    (
                        range,
                        HighlightStyle {
                            underline: Some(UnderlineStyle {
                                thickness: px(1.),
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    )
                }),
        )
    }
}

pub struct MenuBarItem(MenuBarItemKind);

type SubmenuItems = Rc<dyn Fn(&App) -> Vec<MenuBarItem>>;
type CommandPredicate = Rc<dyn Fn(&App) -> bool>;
type CommandLabel = Box<dyn Fn(&App) -> Option<SharedString>>;

pub struct PaletteCommand {
    pub label: SharedString,
    pub action: Box<dyn Action>,
    pub icon: Option<IconName>,
    pub shortcut_context: Option<&'static str>,
    enabled: Option<CommandPredicate>,
}

impl PaletteCommand {
    pub fn is_enabled(&self, cx: &App) -> bool {
        self.enabled.as_ref().is_none_or(|predicate| predicate(cx))
    }
}

enum MenuBarItemKind {
    Command {
        label: MnemonicLabel,
        dynamic_label: Option<CommandLabel>,
        action: Box<dyn Action>,
        icon: Option<IconName>,
        shortcut_context: Option<&'static str>,
        enabled: Option<CommandPredicate>,
        checked: Option<CommandPredicate>,
        in_palette: bool,
        in_toolbar: bool,
    },
    Submenu {
        label: SharedString,
        items: SubmenuItems,
    },
    Separator,
}

impl MenuBarItem {
    pub fn new(message: &'static str, translations: &Translations, action: impl Action) -> Self {
        Self::command(MnemonicLabel::localized(message, translations), action)
    }

    pub fn literal(label: impl Into<SharedString>, action: impl Action) -> Self {
        Self::command(MnemonicLabel::new(label.into(), None), action)
    }

    fn command(label: MnemonicLabel, action: impl Action) -> Self {
        Self(MenuBarItemKind::Command {
            label,
            dynamic_label: None,
            action: Box::new(action),
            icon: None,
            shortcut_context: None,
            enabled: None,
            checked: None,
            in_palette: false,
            in_toolbar: false,
        })
    }

    pub fn submenu(
        message: &'static str,
        translations: &Translations,
        items: impl Fn(&App) -> Vec<Self> + 'static,
    ) -> Self {
        Self(MenuBarItemKind::Submenu {
            label: menu_label(message, translations),
            items: Rc::new(items),
        })
    }

    pub const fn with_icon(mut self, name: IconName) -> Self {
        if let MenuBarItemKind::Command { icon, .. } = &mut self.0 {
            *icon = Some(name);
        }
        self
    }

    pub const fn with_shortcut_context(mut self, context: &'static str) -> Self {
        if let MenuBarItemKind::Command {
            shortcut_context, ..
        } = &mut self.0
        {
            *shortcut_context = Some(context);
        }
        self
    }

    pub const fn separator() -> Self {
        Self(MenuBarItemKind::Separator)
    }

    /// Supplies a label when the menu opens, using the command's existing access key.
    pub fn with_dynamic_label(
        mut self,
        label: impl Fn(&App) -> Option<SharedString> + 'static,
    ) -> Self {
        if let MenuBarItemKind::Command { dynamic_label, .. } = &mut self.0 {
            *dynamic_label = Some(Box::new(label));
        }
        self
    }

    pub fn enabled_when(mut self, predicate: impl Fn(&App) -> bool + 'static) -> Self {
        if let MenuBarItemKind::Command { enabled, .. } = &mut self.0 {
            *enabled = Some(Rc::new(predicate));
        }
        self
    }

    pub fn checked_when(mut self, predicate: impl Fn(&App) -> bool + 'static) -> Self {
        if let MenuBarItemKind::Command { checked, .. } = &mut self.0 {
            *checked = Some(Rc::new(predicate));
        }
        self
    }

    pub const fn in_toolbar(mut self) -> Self {
        if let MenuBarItemKind::Command { in_toolbar, .. } = &mut self.0 {
            *in_toolbar = true;
        }
        self
    }

    pub const fn in_palette(mut self) -> Self {
        if let MenuBarItemKind::Command { in_palette, .. } = &mut self.0 {
            *in_palette = true;
        }
        self
    }

    fn collect_palette_commands(&self, cx: &App, commands: &mut Vec<PaletteCommand>) {
        if let MenuBarItemKind::Submenu { items, .. } = &self.0 {
            for item in items(cx) {
                item.collect_palette_commands(cx, commands);
            }
            return;
        }
        let MenuBarItemKind::Command {
            label,
            dynamic_label,
            action,
            icon,
            shortcut_context,
            enabled,
            in_palette: true,
            ..
        } = &self.0
        else {
            return;
        };

        commands.push(PaletteCommand {
            label: label.resolve(dynamic_label.as_ref(), cx).text,
            action: action.boxed_clone(),
            icon: *icon,
            shortcut_context: *shortcut_context,
            enabled: enabled.clone(),
        });
    }

    fn toolbar_button(&self, editor_focus: &FocusHandle, cx: &App) -> Option<Button> {
        let MenuBarItemKind::Command {
            label,
            dynamic_label,
            action,
            icon: Some(icon),
            shortcut_context,
            in_toolbar: true,
            ..
        } = &self.0
        else {
            return None;
        };

        let label = label.resolve(dynamic_label.as_ref(), cx).text;
        let action = action.boxed_clone();
        let focus = editor_focus.clone();
        Some(
            Button::new(action.name())
                .ghost()
                .icon(*icon)
                .accessibility_label(label.clone())
                .tooltip_with_action(
                    label,
                    action.as_ref(),
                    Some(shortcut_context.unwrap_or(EDITOR_CONTEXT)),
                )
                .disabled(!self.is_enabled(cx))
                .on_click(move |_, window, cx| focus.dispatch_action(action.as_ref(), window, cx)),
        )
    }

    fn is_enabled(&self, cx: &App) -> bool {
        match &self.0 {
            MenuBarItemKind::Command {
                enabled: Some(predicate),
                ..
            } => predicate(cx),
            _ => true,
        }
    }

    fn action_for_mnemonic(&self, key: &str) -> Option<Box<dyn Action>> {
        match &self.0 {
            MenuBarItemKind::Command { label, action, .. } if label.matches_mnemonic(key) => {
                Some(action.boxed_clone())
            }
            _ => None,
        }
    }

    fn add_to_popup(
        &self,
        popup: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let (label, action, icon, shortcut_context, checked) = match &self.0 {
            MenuBarItemKind::Command {
                label,
                dynamic_label,
                action,
                icon,
                shortcut_context,
                checked,
                ..
            } => (
                label.resolve(dynamic_label.as_ref(), cx),
                action,
                icon,
                *shortcut_context,
                checked,
            ),
            MenuBarItemKind::Separator => return popup.separator(),
            MenuBarItemKind::Submenu { label, items } => {
                let items = items(cx);
                if items.is_empty() {
                    return popup.item(PopupMenuItem::new(label.clone()).disabled(true));
                }
                return popup.submenu(label.clone(), window, cx, move |menu, window, cx| {
                    items.iter().fold(menu.scrollable(true), |menu, item| {
                        item.add_to_popup(menu, window, cx)
                    })
                });
            }
        };

        let item = if label.mnemonic.is_none() && shortcut_context.is_none() {
            PopupMenuItem::element(move |_, _| {
                div()
                    .id("menu-label")
                    .max_w(rems(28.))
                    .truncate()
                    .text_ellipsis_middle()
                    .role(Role::Label)
                    .aria_label(label.text.clone())
                    .child(label.text.clone())
            })
        } else {
            let shortcut_action = action.boxed_clone();
            PopupMenuItem::element(move |window, _| {
                let shortcut = command_shortcut(shortcut_action.as_ref(), shortcut_context, window);

                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .id("mnemonic-label")
                            .role(Role::Label)
                            .aria_label(label.text.clone())
                            .child(label.render(true)),
                    )
                    .children(shortcut)
            })
        };

        let item = item
            .action(action.boxed_clone())
            .checked(checked.as_ref().is_some_and(|predicate| predicate(cx)))
            .disabled(!self.is_enabled(cx));
        popup.item(item.when_some(*icon, PopupMenuItem::icon))
    }
}

pub fn command_shortcut(
    action: &dyn Action,
    context: Option<&str>,
    window: &Window,
) -> Option<Kbd> {
    Kbd::binding_for_action(action, Some(context.unwrap_or(EDITOR_CONTEXT)), window)
}

pub struct MenuBarEntry {
    label: MnemonicLabel,
    items: Vec<MenuBarItem>,
}

impl MenuBarEntry {
    pub fn new(
        message: &'static str,
        translations: &Translations,
        items: impl IntoIterator<Item = MenuBarItem>,
    ) -> Self {
        Self {
            label: MnemonicLabel::localized(message, translations),
            items: items.into_iter().collect(),
        }
    }
}

#[derive(IntoElement)]
pub struct CommandToolbar {
    pub menu_bar: Entity<MenuBar>,
    pub editor_focus: FocusHandle,
}

impl RenderOnce for CommandToolbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut toolbar = Toolbar::new("editor-toolbar")
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border);
        let mut first = true;
        for (index, entry) in self.menu_bar.read(cx).entries.iter().enumerate() {
            let mut buttons = entry
                .items
                .iter()
                .filter_map(|item| item.toolbar_button(&self.editor_focus, cx))
                .peekable();
            if buttons.peek().is_none() {
                continue;
            }
            if !first {
                toolbar = toolbar.content(Separator::vertical().h_4());
            }
            first = false;
            toolbar = toolbar.child(
                ToolbarGroup::new(("toolbar-group", index))
                    .label(entry.label.text.clone())
                    .children(buttons),
            );
        }
        toolbar
    }
}

struct OpenMenu {
    view: Entity<PopupMenu>,
    _dismiss: Subscription,
}

pub struct MenuBar {
    entries: Vec<MenuBarEntry>,
    selection: Option<usize>,
    popup: Option<OpenMenu>,
    focus: FocusHandle,
    previous_focus: Option<FocusHandle>,
    _keystrokes: Subscription,
    _activation: Subscription,
}

impl MenuBar {
    pub fn palette_commands(&self, cx: &App) -> Vec<PaletteCommand> {
        let mut commands = Vec::new();
        for item in self.entries.iter().flat_map(|entry| &entry.items) {
            item.collect_palette_commands(cx, &mut commands);
        }
        commands
    }

    pub fn new(
        window: &mut Window,
        cx: &mut App,
        entries: impl Fn(&Translations) -> Vec<MenuBarEntry> + 'static,
    ) -> Entity<Self> {
        let window_handle = window.window_handle();
        cx.new(|cx: &mut Context<Self>| {
            let bar = cx.weak_entity();
            // Mnemonics apply even when the editor content has focus.
            let keystrokes = cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() == window_handle && !window.has_active_dialog(cx) {
                    let _ = bar.update(cx, |bar, cx| bar.on_keystroke(event, window, cx));
                }
            });
            let activation = cx.observe_window_activation(window, |bar, window, cx| {
                if !window.is_window_active() {
                    bar.dismiss(window, cx);
                }
                cx.notify();
            });
            let initial_entries = entries(cx.global::<Translations>());
            cx.observe_global_in::<Translations>(window, move |bar, window, cx| {
                bar.dismiss(window, cx);
                bar.entries = entries(cx.global::<Translations>());
                cx.notify();
            })
            .detach();

            Self {
                entries: initial_entries,
                selection: None,
                popup: None,
                focus: cx.focus_handle(),
                previous_focus: None,
                _keystrokes: keystrokes,
                _activation: activation,
            }
        })
    }

    fn select(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection.is_none() {
            self.previous_focus = window.focused(cx);
        }
        self.selection = Some(index);
        cx.notify();
    }

    fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection == Some(index) && self.popup.is_some() {
            return;
        }

        self.select(index, window, cx);
        let action_context = self.previous_focus.clone();
        let view = PopupMenu::build(window, cx, |menu, window, cx| {
            let menu = self.entries[index]
                .items
                .iter()
                .fold(menu, |menu, item| item.add_to_popup(menu, window, cx));
            match action_context {
                Some(focus) => menu.action_context(focus),
                None => menu,
            }
        });
        let dismiss = cx.subscribe_in(&view, window, |bar, _, _: &DismissEvent, window, cx| {
            bar.dismiss(window, cx);
        });
        view.focus_handle(cx).focus(window, cx);
        self.popup = Some(OpenMenu {
            view,
            _dismiss: dismiss,
        });
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.take().is_none() {
            return;
        }

        let previous_focus = self.previous_focus.take();
        if self.focus.contains_focused(window, cx) {
            if let Some(focus) = previous_focus {
                focus.focus(window, cx);
            } else {
                window.blur(cx);
            }
        }
        self.popup = None;
        cx.notify();
    }

    fn toggle(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection == Some(index) && self.popup.is_some() {
            self.dismiss(window, cx);
        } else {
            self.open(index, window, cx);
        }
    }

    fn move_selection(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.selection else {
            return;
        };
        let count = self.entries.len();
        let next = if forward {
            (current + 1) % count
        } else {
            current.checked_sub(1).unwrap_or(count - 1)
        };

        if self.popup.is_some() {
            self.open(next, window, cx);
        } else {
            self.select(next, window, cx);
        }
    }

    fn on_keystroke(
        &mut self,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.entries.is_empty() || event.input_preference == InputPreference::CharacterInput {
            return;
        }

        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let unmodified = modifiers == Modifiers::default();
        let alt_only = modifiers == Modifiers::alt();
        let bar_focused = self.selection.is_some() && self.popup.is_none();

        if (alt_only || (unmodified && bar_focused))
            && let Some(index) = self
                .entries
                .iter()
                .position(|entry| entry.label.matches_mnemonic(key))
        {
            self.open(index, window, cx);
            cx.stop_propagation();
            return;
        }

        if (unmodified || alt_only)
            && let Some(popup) = &self.popup
            && popup.view.focus_handle(cx).is_focused(window)
            && let Some(index) = self.selection
            && let Some(action) = self.entries[index]
                .items
                .iter()
                .filter(|item| item.is_enabled(cx))
                .find_map(|item| item.action_for_mnemonic(key))
        {
            self.dismiss(window, cx);
            window.dispatch_action(action, cx);
            cx.stop_propagation();
            return;
        }

        if !unmodified {
            return;
        }

        match (key, self.selection) {
            ("alt" | "f10", None) => {
                self.select(0, window, cx);
                self.focus.focus(window, cx);
            }
            ("alt" | "f10", Some(_)) => self.dismiss(window, cx),
            ("escape", Some(_)) if bar_focused => self.dismiss(window, cx),
            ("left" | "right", Some(_)) if bar_focused => {
                self.move_selection(key == "right", window, cx);
            }
            ("enter" | "space" | "up" | "down", Some(index)) if bar_focused => {
                self.open(index, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for MenuBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show_mnemonics = self.selection.is_some()
            || (window.is_window_active() && window.modifiers() == Modifiers::alt());
        div()
            .id("editor-menu-bar")
            .role(Role::MenuBar)
            .track_focus(&self.focus)
            .flex()
            .items_center()
            .size_full()
            .on_action(cx.listener(|this, _: &SelectLeft, window, cx| {
                this.move_selection(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectRight, window, cx| {
                this.move_selection(true, window, cx);
            }))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                if this.popup.is_none() {
                    this.dismiss(window, cx);
                }
            }))
            .children(self.entries.iter().enumerate().map(|(index, entry)| {
                let selected = self.selection == Some(index);
                let label = entry.label.render(show_mnemonics);
                div()
                    .id(index)
                    .relative()
                    .flex()
                    .h_full()
                    .items_center()
                    .child(
                        Button::new("menu")
                            .role(Role::MenuItem)
                            .accessibility_label(entry.label.text.clone())
                            .small()
                            .compact()
                            .ghost()
                            .open(selected)
                            .child(label)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    this.toggle(index, window, cx);
                                }),
                            )
                            .on_click(cx.listener(move |this, event, window, cx| {
                                if !matches!(event, ClickEvent::Mouse(_)) {
                                    this.toggle(index, window, cx);
                                }
                            })),
                    )
                    .on_hover(cx.listener(move |this, hovered, window, cx| {
                        if *hovered && this.popup.is_some() {
                            this.open(index, window, cx);
                        }
                    }))
                    .when_some(
                        self.popup.as_ref().filter(|_| selected),
                        |trigger, popup| {
                            trigger.child(
                                div().absolute().left_0().top_full().child(deferred(
                                    anchored()
                                        .snap_to_window_with_margin(px(8.))
                                        .child(popup.view.clone()),
                                )),
                            )
                        },
                    )
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuBarEntry, MenuBarItem, MenuBarItemKind, MnemonicLabel};
    use crate::{editor::OpenScript, translations::Translations};

    #[test]
    fn literal_menu_items_preserve_ampersands_without_mnemonics() {
        let item = MenuBarItem::literal("R&D && QA.actiona", OpenScript);
        let MenuBarItemKind::Command { label, .. } = &item.0 else {
            panic!("expected a command");
        };

        assert_eq!(label.text.as_ref(), "R&D && QA.actiona");
        assert!(label.mnemonic.is_none());
        assert!(item.action_for_mnemonic("d").is_none());
    }

    #[test]
    fn matches_menu_access_keys() {
        for (text, access_key, range, shortcut) in [
            ("File", Some("f"), Some(0..1), "F"),
            ("File", None, None, "f"),
            ("Save & Close", Some("C"), Some(7..8), "c"),
            ("Save", Some("x"), None, "x"),
            ("Save", Some("sa"), None, "sa"),
            ("Edit", Some(""), None, ""),
            ("À Éditer", Some("é"), Some(3..5), "É"),
        ] {
            let entry = MnemonicLabel::new(text.into(), access_key);
            assert_eq!(entry.text.as_str(), text);
            assert_eq!(entry.matches_mnemonic(shortcut), range.is_some(), "{text}");
            assert!(!entry.matches_mnemonic("escape"), "{text}");
            assert_eq!(entry.mnemonic, range, "{text}");
        }
    }

    #[test]
    fn localizes_menu_labels_and_access_keys() {
        let translations =
            Translations::load(Some("en-US")).expect("load bundled English translations");
        let entry = MenuBarEntry::new(
            "editor-menu-file",
            &translations,
            [
                MenuBarItem::new("editor-menu-file-open", &translations, OpenScript),
                MenuBarItem::submenu("editor-menu-file-recent", &translations, |_| vec![]),
            ],
        );

        assert_eq!(entry.label.text.as_str(), "File");
        assert!(entry.label.matches_mnemonic("f"));
        let MenuBarItemKind::Command { label, .. } = &entry.items[0].0 else {
            panic!("expected Open Script command");
        };
        assert_eq!(label.text.as_str(), "Open Script…");
        assert!(entry.items[0].action_for_mnemonic("o").is_some());

        let MenuBarItemKind::Submenu { label, .. } = &entry.items[1].0 else {
            panic!("expected Open Recent submenu");
        };
        assert_eq!(label.as_str(), "Open Recent");
    }
}
