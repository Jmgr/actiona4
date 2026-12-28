use std::{collections::HashMap, mem, rc::Rc};

use action_definition::{
    actions::{
        ACTION_DEFINITIONS, ActionCategory, ActionDefinition, ActionInstance,
        WithCommonParameters as _, WithDefinition as _,
    },
    parameters::{ParameterKind, ParameterSection, action_list::ActionList},
};
use gpui_kit::{
    Anchor, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    assets::IconName,
    base::{AccordionTrigger, StyledExt as _},
    component::{
        ActiveTheme as _, Disableable as _, ElementExt as _, Icon, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        collapsible::Collapsible,
        dialog::DialogFooter,
        input::InputGroup,
        menu::{DropdownMenu, PopupMenuItem},
        scroll::ScrollableElement as _,
        searchable_list::SearchableListItem,
        select::{SearchableVec, Select, SelectEvent, SelectState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use serde_json::Value;

use super::{
    Field, editor::ParameterEditor, field::FieldTarget, list::ListEditor, section::FieldGrid,
};
use crate::{
    action_icons::create_action_icon,
    description_tooltip::DescriptionTooltip,
    script_panel::{FieldValue, summary::input_summary},
    settings::ai_enabled,
    translations::Translations,
};

pub(super) struct ActionListEditor;

impl ParameterEditor for ActionListEditor {
    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let tr = cx.global::<Translations>();
        let count = field
            .literal
            .as_ref()
            .and_then(Value::as_array)
            .map(Vec::len);
        let text = match count {
            None => tr.text("editor-param-mixed"),
            Some(0) => tr.text("editor-input-add"),
            Some(n) => tr.input_count(n),
        };
        ListEditor::trigger(
            group,
            tr.text("editor-input-edit"),
            text,
            count.unwrap_or_default() == 0,
            WaitDialog::open,
            cx,
        )
    }
}

#[derive(Clone)]
struct Choice {
    definition: &'static ActionDefinition,
    name: SharedString,
}

impl SearchableListItem for Choice {
    type Value = &'static str;
    fn title(&self) -> SharedString {
        self.name.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.definition.id
    }
    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .h_flex()
            .gap_2()
            .child(create_action_icon(self.definition, cx).size_4())
            .child(self.title())
    }
}

/// A card owns its fields for the lifetime of the draft, even while collapsed.
/// Only direct children of the root have an original handler index.
struct WaitCard {
    action: Entity<ActionInstance>,
    parent: Option<usize>,
    children: Vec<usize>,
    origin: Option<usize>,
    fields: Vec<Entity<Field>>,
    expanded: HashMap<(&'static str, ParameterSection), bool>,
    open: bool,
    picker: Option<Entity<SelectState<SearchableVec<Choice>>>>,
}

impl WaitCard {
    fn is_group(definition: &ActionDefinition) -> bool {
        definition
            .parameters
            .iter()
            .any(|p| matches!(p.kind, ParameterKind::ActionList(_)))
    }

    fn commit(&self, window: &mut Window, cx: &mut App) -> bool {
        self.fields
            .iter()
            .all(|field| field.update(cx, |field, cx| field.commit(window, cx)))
    }
}

struct WaitDialog {
    owner: Entity<Field>,
    rows: HashMap<usize, WaitCard>,
    next_id: usize,
    scroll: ScrollHandle,
    mixed: bool,
    reveal_card: Option<usize>,
    invalid: Option<usize>,
    save_failed: bool,
}

impl WaitDialog {
    const ROOT: usize = 0;

    fn open(field: &mut Field, window: &mut Window, cx: &mut Context<Field>) {
        if field.data.disabled || window.has_active_dialog(cx) {
            return;
        }
        let FieldTarget::Script(_, targets) = &field.target else {
            return;
        };
        let definition = ACTION_DEFINITIONS
            .iter()
            .find(|def| def.id == targets.action)
            .expect("group definition");
        let tr = cx.global::<Translations>();
        let title = tr.resolve(definition.name).unwrap_or_default().into_owned();
        let mixed = field.literal.is_none();
        let inputs = field.literal.as_ref().map_or_else(Vec::new, |value| {
            serde_json::from_value::<Vec<ActionInstance>>(value.clone())
                .expect("stored wait inputs")
        });
        field.expanded = true;
        let owner = cx.entity();
        let editor = cx.new(|cx: &mut Context<Self>| {
            let mut dialog = Self {
                owner: owner.clone(),
                rows: HashMap::new(),
                next_id: 0,
                scroll: ScrollHandle::new(),
                mixed,
                reveal_card: None,
                invalid: None,
                save_failed: false,
            };
            dialog.insert((definition.create_instance)(), None, None, window, cx);
            for (index, input) in inputs.into_iter().enumerate() {
                dialog.insert(input, Some(Self::ROOT), Some(index), window, cx);
            }
            dialog
        });
        window.open_dialog(cx, move |dialog, _, cx| {
            let tr = cx.global::<Translations>();
            let close = owner.clone();
            let cancel = owner.clone();
            let apply = editor.clone();
            let body = editor.clone();
            dialog
                .title(title.clone())
                .centered()
                .width(px(640.))
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| close.update(cx, |field, _| field.expanded = false))
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel")
                                .label(tr.text("editor-save-cancel"))
                                .on_click(move |_, window, cx| {
                                    cancel.update(cx, |field, _| field.expanded = false);
                                    window.close_dialog(cx);
                                }),
                        )
                        .child(
                            Button::new("apply")
                                .primary()
                                .label(tr.text("editor-param-apply"))
                                .on_click(move |_, window, cx| {
                                    apply.update(cx, |dialog, cx| dialog.apply(window, cx));
                                }),
                        ),
                )
                .content(move |content, _, _| content.child(body.clone()))
        });
    }

    fn insert(
        &mut self,
        mut action: ActionInstance,
        parent: Option<usize>,
        origin: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let children = match &mut action {
            ActionInstance::And(group) => mem::take(&mut group.action.inputs).into_value(),
            ActionInstance::Or(group) => mem::take(&mut group.action.inputs).into_value(),
            _ => ActionList::default(),
        };
        let picker = WaitCard::is_group(action.definition()).then(|| Self::picker(id, window, cx));
        let action = cx.new(|_| action);
        let fields = if parent.is_some() {
            cx.observe_in(&action, window, move |dialog, action, window, cx| {
                let Some(row) = dialog.rows.get(&id) else {
                    return;
                };
                for (field, data) in row
                    .fields
                    .iter()
                    .zip(FieldValue::for_input(action.read(cx)))
                {
                    field.update(cx, |field, cx| {
                        field.refresh(data, Rc::default(), false, window, cx);
                    });
                }
                cx.notify();
            })
            .detach();
            FieldValue::for_input(action.read(cx))
                .into_iter()
                .map(|data| {
                    cx.new(|cx| {
                        Field::new(
                            data,
                            FieldTarget::Input(action.clone()),
                            Rc::default(),
                            window,
                            cx,
                        )
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        self.rows.insert(
            id,
            WaitCard {
                action,
                parent,
                children: Vec::new(),
                origin,
                fields,
                expanded: HashMap::new(),
                open: true,
                picker,
            },
        );
        if let Some(parent) = parent {
            self.rows
                .get_mut(&parent)
                .expect("parent exists")
                .children
                .push(id);
        }
        for child in children.into_vec() {
            self.insert(child, Some(id), None, window, cx);
        }
        id
    }

    fn inputs(&self, id: usize, cx: &App) -> Vec<ActionInstance> {
        self.rows[&id]
            .children
            .iter()
            .map(|&child| {
                let mut action = self.rows[&child].action.read(cx).clone();
                match &mut action {
                    ActionInstance::And(group) => {
                        group.action.inputs = self.inputs(child, cx).into();
                    }
                    ActionInstance::Or(group) => {
                        group.action.inputs = self.inputs(child, cx).into();
                    }
                    _ => {}
                }
                action
            })
            .collect()
    }

    fn picker(
        parent: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<SearchableVec<Choice>>> {
        let tr = cx.global::<Translations>();
        let mut choices = ACTION_DEFINITIONS
            .iter()
            .filter(|def| {
                def.is_waitable
                    && !WaitCard::is_group(def)
                    && (def.category != ActionCategory::Ai || ai_enabled(cx))
            })
            .map(|definition| Choice {
                definition,
                name: tr
                    .resolve(definition.name)
                    .unwrap_or_default()
                    .into_owned()
                    .into(),
            })
            .collect::<Vec<_>>();
        choices.sort_by(|a, b| tr.compare_labels(&a.name, &b.name));
        let picker = cx.new(|cx| {
            SelectState::new(SearchableVec::new(choices), None, window, cx).searchable(true)
        });
        cx.subscribe_in(&picker, window, move |dialog, picker, event, window, cx| {
            if let SelectEvent::Confirm(Some(id)) = event {
                picker.update(cx, |state, cx| state.set_selected_index(None, window, cx));
                if let Some(def) = ACTION_DEFINITIONS
                    .iter()
                    .find(|def| def.id == *id && def.is_waitable)
                {
                    dialog.add(parent, def, window, cx);
                }
            }
        })
        .detach();
        picker
    }

    fn reveal(&mut self, id: usize, cx: &mut Context<Self>) {
        let mut current = Some(id);
        while let Some(i) = current {
            let row = self.rows.get_mut(&i).expect("card exists");
            row.open = true;
            current = row.parent;
        }
        self.reveal_card = Some(id);
        cx.notify();
    }

    fn add(
        &mut self,
        parent: usize,
        definition: &ActionDefinition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.insert(
            (definition.create_instance)(),
            Some(parent),
            None,
            window,
            cx,
        );
        self.invalid = None;
        self.save_failed = false;
        self.reveal(id, cx);
    }

    fn position(&self, id: usize) -> Option<(usize, usize)> {
        let parent = self.rows.get(&id)?.parent?;
        let i = self.rows[&parent]
            .children
            .iter()
            .position(|&child| child == id)?;
        Some((parent, i))
    }

    fn move_to(&mut self, id: usize, to: usize, cx: &mut Context<Self>) {
        let Some((parent, from)) = self.position(id) else {
            return;
        };
        if from == to || to >= self.rows[&parent].children.len() {
            return;
        }
        let siblings = &mut self.rows.get_mut(&parent).expect("parent exists").children;
        siblings.remove(from);
        siblings.insert(to, id);
        self.reveal_card = Some(id);
        cx.notify();
    }

    fn remove(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some((parent, index)) = self.position(id) else {
            return;
        };
        self.rows
            .get_mut(&parent)
            .expect("parent exists")
            .children
            .remove(index);
        let mut removed = vec![id];
        while let Some(child) = removed.pop() {
            removed.extend(self.rows.remove(&child).expect("card exists").children);
        }
        self.invalid = None;
        self.save_failed = false;
        cx.notify();
    }

    fn commit(&self, id: usize, window: &mut Window, cx: &mut App) -> Result<(), usize> {
        let card = &self.rows[&id];
        if !card.commit(window, cx) {
            return Err(id);
        }
        for &child in &card.children {
            self.commit(child, window, cx)?;
        }
        Ok(())
    }

    fn invalid_input(&self, id: usize, cx: &App) -> Option<usize> {
        let row = &self.rows[&id];
        if !row.action.read(cx).definition().is_waitable
            || (row.picker.is_some() && row.children.is_empty())
        {
            return Some(id);
        }
        row.children
            .iter()
            .find_map(|&child| self.invalid_input(child, cx))
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(id) = self.commit(Self::ROOT, window, cx) {
            self.reveal(id, cx);
            return;
        }
        if let Some(invalid) = self.invalid_input(Self::ROOT, cx) {
            self.invalid = Some(invalid);
            self.reveal(invalid, cx);
            return;
        }
        let root = &self.rows[&Self::ROOT];
        let value = serde_json::to_value(self.inputs(Self::ROOT, cx)).expect("serializable inputs");
        let origins = root
            .children
            .iter()
            .map(|id| self.rows[id].origin)
            .collect::<Vec<_>>();
        let track = !self.mixed
            && matches!(root.action.read(cx), ActionInstance::Or(_))
            && (self.owner.read(cx).literal.as_ref() != Some(&value)
                || origins
                    .iter()
                    .enumerate()
                    .any(|(i, origin)| *origin != Some(i)));
        let accepted = self.owner.update(cx, |field, cx| {
            let accepted =
                field.apply_with_origins(value, track.then_some(origins.as_slice()), window, cx);
            field.expanded = !accepted;
            accepted
        });
        if accepted {
            window.close_dialog(cx);
        } else {
            self.save_failed = true;
            cx.notify();
        }
    }
}

#[derive(Clone)]
struct DragInput {
    id: usize,
    parent: usize,
    label: SharedString,
}

impl Render for DragInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .px_2()
            .py_1()
            .text_sm()
            .bg(cx.theme().popover)
            .child(self.label.clone())
    }
}

impl WaitDialog {
    fn controls(&self, parent: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let tr = cx.global::<Translations>();
        let picker = self.rows[&parent].picker.as_ref().expect("group picker");
        let owner = cx.weak_entity();
        div()
            .id(("wait-controls", parent))
            .test_support()
            .h_flex()
            .gap_2()
            .w_full()
            .child(
                div()
                    .id("wait-picker")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Select::new(picker)
                            .id("add-input")
                            .small()
                            .placeholder(tr.text("editor-input-add"))
                            .accessibility_label(tr.text("editor-input-add"))
                            .menu_width(px(310.)),
                    ),
            )
            .child(
                Button::new("add-group")
                    .small()
                    .icon(IconName::Plus)
                    .label(tr.text("editor-input-group"))
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                        let tr = cx.global::<Translations>();
                        ACTION_DEFINITIONS
                            .iter()
                            .filter(|def| def.is_waitable && WaitCard::is_group(def))
                            .fold(menu, |menu, def| {
                                let owner = owner.clone();
                                let name = tr.resolve(def.name).unwrap_or_default().into_owned();
                                menu.item(
                                    PopupMenuItem::new(name)
                                        .icon(create_action_icon(def, cx))
                                        .on_click(move |_, window, cx| {
                                            let _ = owner.update(cx, |dialog, cx| {
                                                dialog.add(parent, def, window, cx);
                                            });
                                        }),
                                )
                            })
                    }),
            )
    }

    fn header(
        &self,
        id: usize,
        parent: usize,
        index: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = &self.rows[&id];
        let tr = cx.global::<Translations>();
        let action = row.action.read(cx);
        let definition = action.definition();
        let label = tr.input_name(index, definition);
        let summary = if row.picker.is_some() {
            let mut count = tr.input_count(row.children.len()).to_string();
            if let Some(timeout) = action.timeout() {
                count.push_str(" · ");
                count.push_str(&tr.timeout_text(timeout.display_text()));
            }
            count
        } else {
            input_summary(action, tr)
        };
        let tool = |id, icon, key| {
            let label = tr.text(key);
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .tooltip(label.clone())
                .accessibility_label(label)
        };
        let trigger = AccordionTrigger::new("toggle-card")
            .open(row.open)
            .on_change({
                let owner = cx.weak_entity();
                move |open, _, window, cx| {
                    let _ = owner.update(cx, |dialog, cx| {
                        if !open && let Err(invalid) = dialog.commit(id, window, cx) {
                            dialog.reveal(invalid, cx);
                            return;
                        }
                        dialog.rows.get_mut(&id).expect("card exists").open = open;
                        cx.notify();
                    });
                }
            })
            .h_flex()
            .min_w_0()
            .flex_1()
            .gap_2()
            .cursor_pointer()
            .py_1()
            .tooltip(DescriptionTooltip::action(definition).builder())
            .child(
                Icon::new(if row.open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size_4(),
            )
            .child(create_action_icon(definition, cx).size_4())
            .child(div().font_medium().truncate().child(label.clone()))
            .when(!row.open, |el| {
                el.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(summary),
                )
            });
        div()
            .id("wait-header")
            .test_support()
            .h_flex()
            .gap_1()
            .px_1()
            .py_1()
            .rounded_md()
            .bg(cx.theme().muted)
            .child(
                div()
                    .id("drag-item")
                    .test_support()
                    .cursor_grab()
                    .p_1()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(IconName::GripVertical).size_4())
                    .on_drag(DragInput { id, parent, label }, |drag, _, _, cx| {
                        cx.new(|_| drag.clone())
                    }),
            )
            .child(trigger)
            .child(
                tool("move-up", IconName::ArrowUp, "editor-list-up")
                    .disabled(index == 0)
                    .on_click(cx.listener(move |dialog, _, _, cx| {
                        dialog.move_to(id, index.saturating_sub(1), cx);
                    })),
            )
            .child(
                tool("move-down", IconName::ArrowDown, "editor-list-down")
                    .disabled(index + 1 == self.rows[&parent].children.len())
                    .on_click(cx.listener(move |dialog, _, _, cx| {
                        dialog.move_to(id, index + 1, cx);
                    })),
            )
            .child(
                tool("remove-item", IconName::Trash, "editor-list-remove")
                    .on_click(cx.listener(move |dialog, _, _, cx| dialog.remove(id, cx))),
            )
    }

    fn cards(&self, parent: usize, window: &Window, cx: &Context<Self>) -> gpui_kit::Div {
        div().v_flex().w_full().gap_2().children(
            self.rows[&parent]
                .children
                .iter()
                .enumerate()
                .map(|(index, &id)| {
                    let row = &self.rows[&id];
                    let definition = row.action.read(cx).definition();
                    let mut card = Collapsible::new()
                        .open(row.open)
                        .w_full()
                        .child(self.header(id, parent, index, cx));
                    if row.open {
                        let fields = FieldGrid::content(
                            &row.fields,
                            definition.id,
                            &row.expanded,
                            |key| {
                                cx.listener(move |dialog, open: &bool, window, cx| {
                                    let row = dialog.rows.get_mut(&id).expect("card exists");
                                    if !open && !row.commit(window, cx) {
                                        return;
                                    }
                                    row.expanded.insert(key, *open);
                                    cx.notify();
                                })
                            },
                            window,
                            cx,
                        );
                        let body = div()
                            .id("wait-parameters")
                            .test_support()
                            .px_3()
                            .py_1()
                            .w_full()
                            .when(row.picker.is_some(), |el| {
                                el.child(self.cards(id, window, cx))
                                    .child(div().my_2().child(self.controls(id, cx)))
                            })
                            .child(fields);
                        card = card.content(body);
                    }
                    div()
                        .id(("wait-row", id))
                        .test_support()
                        .w_full()
                        .flex_shrink_0()
                        .when(self.reveal_card == Some(id), |el| {
                            // Only scroll vertically. A nested card's left inset belongs to
                            // its group and must stay visible when the card is revealed.
                            let scroll = self.scroll.clone();
                            el.on_prepaint(move |bounds, window, cx| {
                                let viewport = scroll.bounds();
                                let delta = if bounds.top() < viewport.top()
                                    || bounds.size.height > viewport.size.height
                                {
                                    viewport.top() - bounds.top()
                                } else {
                                    (viewport.bottom() - bounds.bottom()).min(Pixels::ZERO)
                                };
                                if delta != Pixels::ZERO {
                                    let mut offset = scroll.offset();
                                    offset.y += delta;
                                    window.defer(cx, move |window, _| {
                                        scroll.set_offset(offset);
                                        window.refresh();
                                    });
                                }
                            })
                        })
                        .border_1()
                        .rounded_md()
                        .border_color(if self.invalid == Some(id) {
                            cx.theme().danger
                        } else {
                            cx.theme().border
                        })
                        .drag_over::<DragInput>(move |style, drag, _, cx| {
                            if drag.parent == parent && drag.id != id {
                                style
                                    .bg(cx.theme().tokens.drop_target)
                                    .border_color(cx.theme().drag_border)
                            } else {
                                style
                            }
                        })
                        .on_drop(cx.listener(move |dialog, drag: &DragInput, _, cx| {
                            if drag.parent == parent {
                                dialog.move_to(drag.id, index, cx);
                            }
                        }))
                        .child(card)
                }),
        )
    }
}

impl Render for WaitDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        let group = &self.rows[&Self::ROOT];
        let all = matches!(group.action.read(cx), ActionInstance::And(_));
        let error = if self.save_failed {
            Some("editor-script-edit-failed")
        } else {
            self.invalid.map(|id| {
                if self.rows[&id].picker.is_some() {
                    "editor-input-required"
                } else {
                    "editor-input-invalid"
                }
            })
        };
        let list = div()
            .id("wait-conditions")
            .test_support()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pr_3()
            .child(self.cards(Self::ROOT, window, cx))
            .vertical_scrollbar(&self.scroll);
        self.reveal_card = None;
        let empty = group.children.is_empty();
        div()
            .id("wait-dialog")
            .test_support()
            .v_flex()
            .w_full()
            .max_h((window.viewport_size().height - px(210.)).max(px(140.)))
            .text_sm()
            .gap_2()
            .when(self.mixed, |el| el.child(tr.text("editor-list-mixed")))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr.text(if all {
                        "editor-input-all"
                    } else {
                        "editor-input-any"
                    })),
            )
            .when(!empty, |el| el.child(list))
            .when_some(error, |el, key| {
                el.child(
                    div()
                        .id("wait-error")
                        .test_support()
                        .text_color(cx.theme().danger)
                        .child(tr.text(key)),
                )
            })
            .child(
                div()
                    .h_flex()
                    .flex_shrink_0()
                    .when(!empty, |el| {
                        el.border_t_1().border_color(cx.theme().border).pt_2()
                    })
                    .child(self.controls(Self::ROOT, cx)),
            )
    }
}
