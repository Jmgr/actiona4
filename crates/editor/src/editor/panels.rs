use std::{
    collections::{BTreeMap, BTreeSet},
    mem,
    rc::Rc,
};

use gpui_kit::{
    AnyElement, AnyView, AnyWindowHandle, App, AppContext as _, Context, Div, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowOptions,
    assets::IconName,
    base::{
        Placement, ResizeHandleContext, StyledExt,
        dock::{
            DockArea, DockAreaRenderer, DockLayout, DockPlacement, DragPanel, DropIndicator,
            InsertTarget, TabGroupContext, TabGroupRenderer,
        },
    },
    component::{ActiveTheme as _, Sizable, button::Button, dock::DockSkin},
    div,
    prelude::FluentBuilder as _,
    px, size,
};

use super::{EDITOR_CONTEXT, Editor, PanelKind, Translations};
use crate::shortcuts::COMMANDS;

pub(super) struct Panels {
    pub(super) hidden: BTreeSet<PanelKind>,
    pub(super) detached: BTreeMap<PanelKind, AnyWindowHandle>,
}

impl Panels {
    pub(super) fn new(mut hidden: BTreeSet<PanelKind>) -> Self {
        hidden.remove(&PanelKind::Script);
        Self {
            hidden,
            detached: BTreeMap::new(),
        }
    }
}

impl PanelKind {
    fn title(self, cx: &App) -> SharedString {
        cx.global::<Translations>().text(match self {
            Self::Actions => "editor-panel-actions",
            Self::Script => "editor-panel-script",
            Self::Parameters => "editor-panel-parameters",
        })
    }
}

const ACTIONS_WIDTH: f32 = 256.;
const PARAMETERS_WIDTH: f32 = 416.;

impl Editor {
    pub(super) fn initialize_layout(&self, window: &mut Window, cx: &mut App) {
        // Keep all panels in one split tree so moving Script never leaves an empty center.
        let mut layout = DockLayout::h_split();
        let mut script_width = window.viewport_size().width;
        let show_parameters = !self.panels.hidden.contains(&PanelKind::Parameters);
        if show_parameters {
            script_width -= px(PARAMETERS_WIDTH);
        }
        if !self.panels.hidden.contains(&PanelKind::Actions) {
            script_width -= px(ACTIONS_WIDTH);
            layout = layout.child(
                DockLayout::tabs().panel(self.actions.clone()),
                Some(px(ACTIONS_WIDTH)),
            );
        }
        layout = layout.child(
            DockLayout::tabs().panel(self.script_panel.clone()),
            Some(script_width.max(px(200.))),
        );
        if show_parameters {
            layout = layout.child(
                DockLayout::tabs().panel(self.parameters_panel.clone()),
                Some(px(PARAMETERS_WIDTH)),
            );
        }
        self.dock_area
            .update(cx, |area, cx| area.set_center(layout, window, cx));
    }

    fn add_panel(&self, kind: PanelKind, window: &mut Window, cx: &mut App) {
        self.dock_area.update(cx, |area, cx| {
            let (id, placement, width) = match kind {
                PanelKind::Actions => {
                    area.add_panel(
                        self.actions.clone(),
                        DockPlacement::Center,
                        None,
                        window,
                        cx,
                    );
                    (self.actions.entity_id(), Placement::Left, ACTIONS_WIDTH)
                }
                PanelKind::Parameters => {
                    area.add_panel(
                        self.parameters_panel.clone(),
                        DockPlacement::Center,
                        None,
                        window,
                        cx,
                    );
                    (
                        self.parameters_panel.entity_id(),
                        Placement::Right,
                        PARAMETERS_WIDTH,
                    )
                }
                PanelKind::Script => return,
            };
            // Restore the side panel beside the current layout, preserving existing groups.
            let node = area
                .layout(DockPlacement::Center)
                .expect("center layout")
                .root()
                .id();
            area.move_panel(
                id.into(),
                InsertTarget::Split {
                    node,
                    placement,
                    size: Some(px(width)),
                },
                window,
                cx,
            );
        });
    }

    fn remove_panel(&self, kind: PanelKind, window: &mut Window, cx: &mut App) {
        self.dock_area.update(cx, |area, cx| match kind {
            PanelKind::Actions => area.remove_panel(self.actions.clone(), window, cx),
            PanelKind::Script => {}
            PanelKind::Parameters => area.remove_panel(self.parameters_panel.clone(), window, cx),
        });
    }

    pub(super) fn commit_parameters(&self, window: &mut Window, cx: &mut App) -> bool {
        let commit = |window: &mut Window, cx: &mut App| {
            self.parameters_panel
                .update(cx, |panel, cx| panel.commit(window, cx))
        };
        if let Some(handle) = self.panels.detached.get(&PanelKind::Parameters) {
            handle
                .update(cx, |_, window, cx| commit(window, cx))
                .unwrap_or(false)
        } else {
            commit(window, cx)
        }
    }

    pub(super) fn toggle_panel(
        &mut self,
        kind: PanelKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panels.hidden.remove(&kind) {
            self.add_panel(kind, window, cx);
            cx.notify();
        } else {
            self.hide_or_dock(kind, false, window, cx);
        }
    }

    fn hide_or_dock(
        &mut self,
        kind: PanelKind,
        dock: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if kind == PanelKind::Script
            || self.panels.hidden.contains(&kind)
            || !self.commit_edit(window, cx)
        {
            return;
        }
        if let Some(handle) = self.panels.detached.remove(&kind) {
            if kind == PanelKind::Parameters {
                self.parameters_panel
                    .update(cx, |panel, cx| panel.bind_window(window, cx));
            }
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            if dock {
                self.add_panel(kind, window, cx);
            }
        } else if !dock {
            self.remove_panel(kind, window, cx);
        }
        if !dock {
            self.panels.hidden.insert(kind);
        }
        if window.focused(cx).is_none() {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn close_panels(&mut self, cx: &mut App) {
        for handle in mem::take(&mut self.panels.detached).into_values() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    pub(super) fn detach_panel(
        &mut self,
        kind: PanelKind,
        saved: Option<WindowBounds>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panels.detached.contains_key(&kind)
            || self.panels.hidden.contains(&kind)
            || !self.commit_edit(window, cx)
        {
            return;
        }
        let (view, focus, width): (AnyView, _, _) = match kind {
            PanelKind::Actions => (
                self.actions.clone().into(),
                self.actions.focus_handle(cx),
                320.,
            ),
            PanelKind::Script => return,
            PanelKind::Parameters => (
                self.parameters_panel.clone().into(),
                self.parameters_panel.focus_handle(cx),
                440.,
            ),
        };
        let host = Host {
            editor: cx.weak_entity(),
            main: window.window_handle(),
        };
        let saved = saved.filter(|bounds| {
            cx.displays()
                .iter()
                .any(|display| display.bounds().intersects(&bounds.get_bounds()))
        });
        let options = WindowOptions {
            window_bounds: Some(saved.unwrap_or_else(|| {
                WindowBounds::centered(
                    window.display(cx).map(|d| d.id()),
                    size(px(width), px(600.)),
                    cx,
                )
            })),
            titlebar: Some(TitlebarOptions {
                title: Some(kind.title(cx)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let parameters = self.parameters_panel.clone();
        let main_focus = self.focus.clone();
        let result = gpui_kit::open_window(options, cx, move |window, cx| {
            #[cfg(target_os = "linux")]
            crate::restore_window_position(window, saved);
            let close = host.clone();
            window.on_window_should_close(cx, move |_, cx| {
                close.return_panel(kind, false, cx);
                false
            });
            if kind == PanelKind::Parameters {
                parameters.update(cx, |panel, cx| panel.bind_window(window, cx));
            }
            focus.focus(window, cx);
            cx.new(|cx| {
                cx.observe_global_in::<Translations>(window, move |_, window, cx| {
                    window.set_window_title(&kind.title(cx));
                    cx.notify();
                })
                .detach();
                DetachedPanel {
                    host,
                    kind,
                    view,
                    main_focus,
                }
            })
        });
        match result {
            Ok((handle, _)) => {
                self.remove_panel(kind, window, cx);
                self.panels.detached.insert(kind, handle);
                cx.notify();
            }
            Err(err) => eprintln!("Failed to detach panel: {err}"),
        }
    }
}

#[derive(Clone)]
struct Host {
    editor: WeakEntity<Editor>,
    main: AnyWindowHandle,
}

impl Host {
    // Let GPUI finish dispatching the event before removing its window.
    fn return_panel(&self, kind: PanelKind, dock: bool, cx: &mut App) {
        let host = self.clone();
        cx.defer(move |cx| {
            let _ = host.main.update(cx, |_, window, cx| {
                let _ = host
                    .editor
                    .update(cx, |editor, cx| editor.hide_or_dock(kind, dock, window, cx));
            });
        });
    }

    fn controls(&self, kind: PanelKind, detached: bool, cx: &App) -> Div {
        let tr = cx.global::<Translations>();
        let host = self.clone();
        let close = self.clone();
        let control = |id: &'static str, icon: IconName, label: &'static str| {
            let label = tr.text(label);
            Button::new((id, kind as usize))
                .icon(icon)
                .small()
                .outline()
                .rounded(px(4.))
                .tab_stop(false)
                .accessibility_label(label.clone())
                .tooltip(label)
        };
        let toggle = if detached {
            control("dock-panel", IconName::WindowRestore, "editor-panel-dock")
        } else {
            control(
                "detach-panel",
                IconName::ExternalLink,
                "editor-panel-detach",
            )
        };
        div()
            .h_flex()
            .flex_shrink_0()
            .gap_1()
            .child(toggle.on_click(move |_, window, cx| {
                if detached {
                    host.return_panel(kind, true, cx);
                } else {
                    let _ = host
                        .editor
                        .update(cx, |editor, cx| editor.detach_panel(kind, None, window, cx));
                }
            }))
            .child(
                control("close-panel", IconName::Close, "editor-panel-close")
                    .on_click(move |_, _, cx| close.return_panel(kind, false, cx)),
            )
    }
}

struct DetachedPanel {
    host: Host,
    kind: PanelKind,
    view: AnyView,
    main_focus: FocusHandle,
}

fn header(cx: &App) -> Div {
    div()
        .h_flex()
        .h_8()
        .items_center()
        .flex_shrink_0()
        .gap_1()
        .px_2()
        .text_sm()
        .bg(cx.theme().tokens.tab_bar)
        .border_b_1()
        .border_color(cx.theme().border)
}

impl Render for DetachedPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main = self.host.main;
        let root = div()
            .v_flex()
            .size_full()
            .key_context(EDITOR_CONTEXT)
            .when(super::needs_title_bar(window), |root| {
                let host = self.host.clone();
                let kind = self.kind;
                root.child(
                    super::title_bar(kind.title(cx))
                        .on_close_window(move |_, _, cx| host.return_panel(kind, false, cx)),
                )
            })
            .child(
                header(cx)
                    .child(div().flex_1().child(self.kind.title(cx)))
                    .child(self.host.controls(self.kind, true, cx)),
            )
            .child(div().flex_1().min_h_0().child(self.view.clone()));
        // Input controls handle their own shortcuts before they bubble here.
        COMMANDS.iter().fold(root, |root, command| {
            let focus = self.main_focus.clone();
            root.on_boxed_action(command.action().as_ref(), move |action, _, cx| {
                let action = action.boxed_clone();
                let focus = focus.clone();
                cx.defer(move |cx| {
                    let _ = main.update(cx, |_, window, cx| {
                        focus.dispatch_action(action.as_ref(), window, cx);
                    });
                });
            })
        })
    }
}

pub(super) fn dock_area(window: &mut Window, cx: &mut Context<Editor>) -> Entity<DockArea> {
    let host = Host {
        main: window.window_handle(),
        editor: cx.weak_entity(),
    };
    cx.new(|cx| {
        let skin = DockSkin::new(cx);
        DockArea::new("actiona-editor", None, window, cx)
            .with_renderer(Rc::new(EditorSkin { skin, host }))
    })
}

struct EditorSkin {
    skin: Rc<DockSkin>,
    host: Host,
}

impl DockAreaRenderer for EditorSkin {
    fn render_split_handle(
        &self,
        handle: &ResizeHandleContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.skin.render_split_handle(handle, window, cx)
    }
    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(Tabs {
            base: self.skin.tab_group_renderer(),
            host: self.host.clone(),
        })
    }
}

struct Tabs {
    base: Rc<dyn TabGroupRenderer>,
    host: Host,
}

struct Preview(SharedString);
impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        header(cx).child(self.0.clone())
    }
}

fn draggable_tab(
    tab: Stateful<Div>,
    group: &TabGroupContext,
    ix: usize,
    title: SharedString,
    cx: &App,
) -> Stateful<Div> {
    let drag = group.drag_panel(ix, cx).filter(|_| group.is_draggable());
    tab.when_some(drag, |tab, drag| {
        tab.cursor_grab().on_drag(drag, move |drag, offset, _, cx| {
            cx.stop_propagation();
            drag.set_drag_offset(offset);
            drag.set_preview_size(size(px(120.), px(32.)));
            cx.new(|_| Preview(title.clone()))
        })
    })
}

impl TabGroupRenderer for Tabs {
    fn render_tab_bar(&self, group: &TabGroupContext, _: &mut Window, cx: &mut App) -> AnyElement {
        if group.panels().is_empty() {
            return gpui_kit::Empty.into_any_element();
        }
        let mut bar = header(cx);
        let mut active = None;
        for (ix, panel) in group.panels().iter().enumerate() {
            let kind = match panel.panel_name(cx) {
                "action-list" => PanelKind::Actions,
                "script" => PanelKind::Script,
                "parameters" => PanelKind::Parameters,
                _ => continue,
            };
            let selected = ix == group.active_ix();
            if selected {
                active = Some(kind);
            }
            let select = group.clone();
            let drop_target = group.clone();
            let title = kind.title(cx);
            bar = bar.child(
                div()
                    .id(("panel-tab", ix))
                    .h_full()
                    .h_flex()
                    .items_center()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .when(group.panels().len() == 1, |tab| tab.flex_1())
                    .drag_over::<DragPanel>(|style, _, _, cx| {
                        style.bg(cx.theme().tokens.drop_target)
                    })
                    .when(group.panels().len() > 1, |tab| {
                        tab.cursor_pointer()
                            .px_1()
                            .when(selected, |tab| {
                                tab.border_b_2().border_color(cx.theme().primary)
                            })
                            .when(!selected, |tab| tab.text_color(cx.theme().muted_foreground))
                    })
                    .child(title.clone())
                    .on_click(move |_, window, cx| select.select_tab(ix, window, cx))
                    .on_drop(move |drag: &DragPanel, window, cx| {
                        drop_target.drop_panel(drag.clone(), Some(ix), true, window, cx);
                    })
                    .map(|tab| draggable_tab(tab, group, ix, title, cx)),
            );
        }
        let target = group.clone();
        bar.when(group.panels().len() > 1, |bar| {
            let space = div()
                .id("panel-tab-space")
                .flex_1()
                .h_full()
                .drag_over::<DragPanel>(|style, _, _, cx| style.bg(cx.theme().tokens.drop_target))
                .on_drop(move |drag: &DragPanel, window, cx| {
                    let ix = (drag.source() == target.node()).then(|| target.panels().len() - 1);
                    target.drop_panel(drag.clone(), ix, true, window, cx);
                });
            bar.child(space.when_some(active, |space, kind| {
                draggable_tab(space, group, group.active_ix(), kind.title(cx), cx)
            }))
        })
        .when_some(
            active.filter(|kind| *kind != PanelKind::Script),
            |bar, kind| bar.child(self.host.controls(kind, false, cx)),
        )
        .into_any_element()
    }

    fn render_active_panel(
        &self,
        panel: AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.base.render_active_panel(panel, group, window, cx)
    }

    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.base.render_drop_indicator(indicator, window, cx)
    }
}
