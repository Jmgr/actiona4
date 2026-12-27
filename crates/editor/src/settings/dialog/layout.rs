use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, Orientation, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window,
    assets::IconName,
    base::StyledExt as _,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        group_box::GroupBox,
        h_resizable,
        input::{Escape, Input, InputEvent, InputState},
        resizable_panel,
        scroll::ScrollableElement as _,
    },
    container_query, div,
    prelude::FluentBuilder as _,
    px, transparent_black,
};

use super::SettingsDialog;
use crate::translations::Translations;

/// The section title's translation key also identifies it across locale and filter changes.
pub(super) struct Page {
    pub id: &'static str,
    pub icon: Icon,
    pub rows: Vec<Row>,
}

pub(super) struct Row {
    label: SharedString,
    description: Option<SharedString>,
    control: AnyElement,
    show_label: bool,
}

impl Row {
    pub(super) fn new(label: SharedString, control: impl IntoElement) -> Self {
        Self {
            label,
            description: None,
            control: control.into_any_element(),
            show_label: true,
        }
    }

    pub(super) fn description(mut self, description: SharedString) -> Self {
        self.description = Some(description);
        self
    }

    pub(super) const fn unlabeled(mut self) -> Self {
        self.show_label = false;
        self
    }

    fn matches(&self, query: &str) -> bool {
        self.label.to_lowercase().contains(query)
            || self
                .description
                .as_ref()
                .is_some_and(|text| text.to_lowercase().contains(query))
    }

    fn render(self, stacked: bool, cx: &App) -> Div {
        div()
            .w_full()
            .gap_3()
            .when(stacked, |row| row.v_flex())
            .when(!stacked, |row| {
                row.h_flex().items_center().justify_between()
            })
            .when(self.show_label, |row| {
                row.child(
                    div()
                        .v_flex()
                        .text_sm()
                        .whitespace_normal()
                        .when(!stacked, |label| label.flex_1().min_w_0())
                        .child(self.label)
                        .when_some(self.description, |label, text| {
                            label.child(div().text_color(cx.theme().muted_foreground).child(text))
                        }),
                )
            })
            .child(self.control)
    }
}

impl Page {
    fn render(self, cx: &App) -> Stateful<Div> {
        let title = cx.global::<Translations>().text(self.id);
        div()
            .id(format!("{}-content", self.id))
            .role(Role::TabPanel)
            .aria_label(title.clone())
            .v_flex()
            .size_full()
            .child(
                div()
                    .p_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(title),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(container_query(move |size, _, cx| {
                        div()
                            .id("settings-rows")
                            .size_full()
                            .p_4()
                            .child(
                                GroupBox::new().gap_4().children(
                                    self.rows
                                        .into_iter()
                                        .map(|row| row.render(size.width <= px(480.), cx)),
                                ),
                            )
                            .overflow_y_scrollbar()
                    })),
            )
    }
}

pub(super) struct Navigation {
    selected: &'static str,
    focus: FocusHandle,
    search: Entity<InputState>,
    _subscription: Subscription,
}

impl Navigation {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsDialog>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            selected: "editor-settings-general",
            focus: cx.focus_handle().tab_stop(true),
            search,
            _subscription: subscription,
        }
    }

    pub(super) fn open(&self, window: &mut Window, cx: &mut App) {
        self.search.update(cx, |input, cx| input.clean(window, cx));
        self.search.focus_handle(cx).focus(window, cx);
    }
}

impl SettingsDialog {
    fn select_section(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        // Removing the page can prevent the focused number input from emitting Blur.
        if self.navigation.selected == "editor-settings-general" && id != self.navigation.selected {
            self.commit_limits(window, cx);
        }
        self.navigation.selected = id;
        self.navigation.focus.focus(window, cx);
        cx.notify();
    }

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        ids: &[&'static str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = ids.iter().position(|&id| id == self.navigation.selected) else {
            return;
        };
        let stroke = &event.keystroke;
        let mods = &stroke.modifiers;
        let sidebar = self.navigation.focus.is_focused(window) && !mods.modified();
        let last = ids.len() - 1;
        let target = match stroke.key.as_str() {
            "home" if sidebar => 0,
            "end" if sidebar => last,
            "up" if sidebar => (index + last) % ids.len(),
            "down" if sidebar => (index + 1) % ids.len(),
            "tab" if *mods == Modifiers::control_shift() => (index + last) % ids.len(),
            "tab" if *mods == Modifiers::control() => (index + 1) % ids.len(),
            _ => return,
        };
        cx.stop_propagation();
        self.select_section(ids[target], window, cx);
    }
}

impl Navigation {
    fn sidebar(&self, pages: &[Page], cx: &Context<SettingsDialog>) -> Div {
        let tr = cx.global::<Translations>();
        let sections = div()
            .id("settings-sections")
            .role(Role::TabList)
            .aria_orientation(Orientation::Vertical)
            .aria_label(tr.text("editor-settings-title"))
            .v_flex()
            .gap_1()
            .children(pages.iter().map(|page| {
                let id = page.id;
                let title = tr.text(id);
                let active = self.selected == id;
                let ring = cx.theme().ring;
                let accent = cx.theme().sidebar_accent;
                div()
                    .id(id)
                    .test_support()
                    .role(Role::Tab)
                    .aria_label(title.clone())
                    .aria_selected(active)
                    .h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .text_sm()
                    .cursor_pointer()
                    .border_1()
                    .border_color(transparent_black())
                    .hover(move |row| row.bg(accent))
                    // Only the active section is in the tab order. The focus handle moves
                    // with it so the next Tab always enters the newly displayed controls.
                    .when(active, |row| {
                        row.track_focus(&self.focus)
                            .bg(accent)
                            .font_medium()
                            .focus_visible(move |row| row.border_color(ring))
                    })
                    .child(page.icon.clone().small())
                    .child(title)
                    .on_click(cx.listener(move |dialog, _, window, cx| {
                        dialog.select_section(id, window, cx);
                    }))
            }));
        div()
            .v_flex()
            .size_full()
            .p_3()
            .gap_3()
            .child(
                div()
                    .on_action(cx.listener(|dialog, _: &Escape, window, cx| {
                        let search = &dialog.navigation.search;
                        if search.read(cx).value().is_empty() {
                            cx.propagate();
                        } else {
                            search.update(cx, |input, cx| input.clean(window, cx));
                        }
                    }))
                    .child(
                        Input::new(&self.search)
                            .prefix(Icon::new(IconName::Search))
                            .aria_label(tr.text("editor-settings-search"))
                            .cleanable(true),
                    ),
            )
            .child(sections)
    }

    pub(super) fn render(
        &mut self,
        mut pages: Vec<Page>,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) -> Div {
        let search_label = cx.global::<Translations>().text("editor-settings-search");
        if self.search.read(cx).presentation().placeholder() != search_label.as_ref() {
            self.search.update(cx, |input, cx| {
                input.set_placeholder(search_label, window, cx);
            });
        }
        let query = self.search.read(cx).value().trim().to_lowercase();
        if !query.is_empty() {
            let tr = cx.global::<Translations>();
            pages.retain_mut(|page| {
                if !tr.text(page.id).to_lowercase().contains(&query) {
                    page.rows.retain(|row| row.matches(&query));
                }
                !page.rows.is_empty()
            });
        }
        let ids = pages.iter().map(|page| page.id).collect::<Vec<_>>();
        if !ids.contains(&self.selected)
            && let Some(&first) = ids.first()
        {
            self.selected = first;
        }
        let sidebar = self.sidebar(&pages, cx);
        let content = pages
            .into_iter()
            .find(|page| page.id == self.selected)
            .map_or_else(
                || {
                    div()
                        .id("settings-empty")
                        .p_4()
                        .text_sm()
                        .child(cx.global::<Translations>().text("editor-settings-empty"))
                },
                |page| page.render(cx),
            );
        div()
            .size_full()
            .capture_key_down(cx.listener(move |dialog, event, window, cx| {
                dialog.key_down(event, &ids, window, cx);
            }))
            .child(
                h_resizable("editor-settings")
                    .child(
                        resizable_panel()
                            .size(px(180.))
                            .size_range(px(160.)..px(360.))
                            .child(sidebar),
                    )
                    .child(resizable_panel().child(content)),
            )
    }
}
