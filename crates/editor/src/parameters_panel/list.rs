use action_definition::parameters::{
    array::{Array, ArrayItem},
    branches::BranchNameError,
    labelled_branches::LabelledBranch,
};
use gpui_kit::{
    Anchor, App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    assets::IconName,
    base::{
        StyledExt as _,
        input::{EditorState, Enter, IndentInline, InputEvent, InputState, OutdentInline},
    },
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        dialog::DialogFooter,
        input::{Editor, Input, InputGroup, InputGroupButton},
        menu::{DropdownMenu, PopupMenuItem},
        scroll::ScrollableElement as _,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use serde::Deserialize as _;
use serde_json::{Value, json};

use super::{
    Field, array::ItemType, branches::BranchesEditor, codec, editor::LineInput,
    labelled_branches::LabelledBranchesEditor, multiline::MultilineEditor,
    source_code::SourceCodeEditor,
};
use crate::translations::Translations;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum ListKind {
    Array,
    Branches,
    Cases,
}

impl ListKind {
    const fn empty(self) -> &'static str {
        match self {
            Self::Cases => "editor-cases-empty",
            _ => "editor-list-empty",
        }
    }
}

pub(super) enum ListError {
    Name(BranchNameError),
    Value(usize, &'static str),
    Save,
}

impl ListError {
    const fn index(&self) -> Option<usize> {
        match self {
            Self::Name(BranchNameError::Empty(i) | BranchNameError::Duplicate(i))
            | Self::Value(i, _) => Some(*i),
            Self::Save => None,
        }
    }

    const fn message(&self) -> &'static str {
        match self {
            Self::Name(BranchNameError::Empty(_)) => "editor-branches-empty",
            Self::Name(BranchNameError::Duplicate(_)) => "editor-branches-duplicate",
            Self::Value(_, key) => key,
            Self::Save => "editor-script-edit-failed",
        }
    }
}

enum Cell {
    Text(LineInput),
    Number(LineInput),
    Boolean(bool),
    Null,
    Expression(Entity<EditorState>),
}

impl Cell {
    fn line(text: String, window: &mut Window, cx: &mut Context<ListEditor>) -> LineInput {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        cx.subscribe(&input, |list, _, event, cx| list.on_input(event, cx))
            .detach();
        input
    }

    fn new(item: ArrayItem, window: &mut Window, cx: &mut Context<ListEditor>) -> Self {
        match item {
            ArrayItem::Text(text) => Self::Text(Self::line(text, window, cx)),
            ArrayItem::Number(n) => Self::Number(Self::line(n.to_string(), window, cx)),
            ArrayItem::Boolean(b) => Self::Boolean(b),
            ArrayItem::Null => Self::Null,
            ArrayItem::Expression(source) => {
                Self::expression(source, "editor-param-expression-hint", window, cx)
            }
        }
    }

    fn expression(
        source: String,
        hint: &'static str,
        window: &mut Window,
        cx: &mut Context<ListEditor>,
    ) -> Self {
        let input = SourceCodeEditor::inline_input(window, cx);
        input.update(cx, |input, cx| {
            input.set_placeholder(cx.global::<Translations>().text(hint), window, cx);
            input.set_value(source, window, cx);
        });
        cx.subscribe(&input, |list, _, event, cx| list.on_input(event, cx))
            .detach();
        Self::Expression(input)
    }

    const fn kind(&self) -> ItemType {
        match self {
            Self::Text(_) => ItemType::Text,
            Self::Number(_) => ItemType::Number,
            Self::Boolean(_) => ItemType::Boolean,
            Self::Null => ItemType::Null,
            Self::Expression(_) => ItemType::Expression,
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        let handle = match self {
            Self::Text(input) | Self::Number(input) => input.focus_handle(cx),
            Self::Expression(input) => input.focus_handle(cx),
            Self::Boolean(_) | Self::Null => return,
        };
        handle.focus(window, cx);
    }

    fn item(&self, cx: &App) -> Result<ArrayItem, &'static str> {
        Ok(match self {
            Self::Text(input) => ArrayItem::Text(input.read(cx).value().to_string()),
            Self::Number(input) => ArrayItem::Number(
                input
                    .read(cx)
                    .value()
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or("editor-param-decimal")?,
            ),
            Self::Boolean(b) => ArrayItem::Boolean(*b),
            Self::Null => ArrayItem::Null,
            Self::Expression(input) => {
                let source = input.read(cx).value();
                if source.trim().is_empty() {
                    return Err("editor-array-expression-required");
                }
                ArrayItem::Expression(source.to_string())
            }
        })
    }
}

struct Row {
    // Stable across moves. IDs from the original list also identify branch subtrees.
    id: usize,
    case_name: Option<LineInput>,
    cell: Cell,
}

impl Row {
    fn new(
        id: usize,
        kind: ListKind,
        item: Option<&Value>,
        window: &mut Window,
        cx: &mut Context<ListEditor>,
    ) -> Self {
        let (case_name, cell) = match kind {
            ListKind::Cases => {
                let case = item.map_or_else(LabelledBranch::default, |v| {
                    LabelledBranch::deserialize(v).expect("stored case")
                });
                let name = Cell::line(case.name, window, cx);
                let value = Cell::expression(
                    case.value.inner().to_owned(),
                    "editor-cases-example",
                    window,
                    cx,
                );
                (Some(name), value)
            }
            ListKind::Branches => {
                let name = item.map_or_else(String::new, |v| {
                    v.as_str().expect("stored branch").to_owned()
                });
                (None, Cell::Text(Cell::line(name, window, cx)))
            }
            ListKind::Array => {
                let item = item.map_or_else(
                    || ArrayItem::Text(String::new()),
                    |v| ArrayItem::deserialize(v).expect("stored array item"),
                );
                (None, Cell::new(item, window, cx))
            }
        };
        Self {
            id,
            case_name,
            cell,
        }
    }

    fn focus(&self, name: bool, window: &mut Window, cx: &mut App) {
        if name && let Some(input) = &self.case_name {
            input.focus_handle(cx).focus(window, cx);
        } else {
            self.cell.focus(window, cx);
        }
    }
}

struct DraggedRow(usize);

impl Render for DraggedRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .px_3()
            .py_1()
            .child((self.0 + 1).to_string())
    }
}

pub(super) struct ListEditor {
    field: Entity<Field>,
    kind: ListKind,
    mixed: bool,
    rows: Vec<Row>,
    original_len: usize,
    next_id: usize,
    error: Option<ListError>,
    scroll: ScrollHandle,
}

impl ListEditor {
    const CASE_NAME_WIDTH: f32 = 170.;

    fn on_input(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) && self.error.is_some() {
            self.error = self.value(cx).err();
            cx.notify();
        }
    }

    pub fn control(
        kind: ListKind,
        preview: Option<String>,
        group: InputGroup,
        cx: &Context<Field>,
    ) -> InputGroup {
        let tr = cx.global::<Translations>();
        let label = tr.text(match kind {
            ListKind::Array => "editor-array-edit",
            ListKind::Branches => "editor-branches-edit",
            ListKind::Cases => "editor-cases-edit",
        });
        let empty = preview.as_ref().is_none_or(String::is_empty);
        let text = match preview {
            None => tr.text("editor-param-mixed"),
            Some(text) if text.is_empty() => tr.text(kind.empty()),
            Some(text) => text.into(),
        };
        Self::trigger(
            group,
            label,
            text,
            empty,
            move |field, window, cx| Self::open(field, kind, window, cx),
            cx,
        )
    }

    pub fn trigger(
        group: InputGroup,
        label: SharedString,
        text: SharedString,
        empty: bool,
        open: impl Fn(&mut Field, &mut Window, &mut Context<Field>) + Copy + 'static,
        cx: &Context<Field>,
    ) -> InputGroup {
        let trigger = div()
            .id("list-preview")
            .test_support()
            .size_full()
            .flex()
            .items_center()
            .px_2()
            .cursor_pointer()
            .when(!empty, |el| el.text_color(cx.theme().foreground))
            .child(div().truncate().child(text))
            .on_click(cx.listener(move |field, _, window, cx| open(field, window, cx)));
        group.addon(Field::value_addon().child(trigger)).addon(
            Field::end_addon("edit-list-addon").child(
                InputGroupButton::new("edit-list")
                    .label("…")
                    .tooltip(label.clone())
                    .accessibility_label(label)
                    .on_click(cx.listener(move |field, _, window, cx| {
                        open(field, window, cx);
                    })),
            ),
        )
    }

    fn open(field: &mut Field, kind: ListKind, window: &mut Window, cx: &mut Context<Field>) {
        if field.data.disabled || window.has_active_dialog(cx) {
            return;
        }
        let mixed = field.literal.is_none();
        let items = field
            .literal
            .as_ref()
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let title = field.name(cx);
        let owner = cx.entity();
        field.expanded = true;
        let editor = cx.new(|cx| Self {
            field: owner.clone(),
            kind,
            mixed,
            original_len: items.len(),
            next_id: items.len(),
            rows: items
                .iter()
                .enumerate()
                .map(|(id, item)| Row::new(id, kind, Some(item), window, cx))
                .collect(),
            scroll: ScrollHandle::new(),
            error: None,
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
                                    apply.update(cx, |editor, cx| editor.apply(window, cx));
                                }),
                        ),
                )
                .content(move |content, window, _| {
                    content
                        .h((window.viewport_size().height - px(210.)).clamp(px(140.), px(360.)))
                        .child(body.clone())
                })
        });
    }

    fn value(&self, cx: &App) -> Result<Value, ListError> {
        match self.kind {
            ListKind::Array => {
                let items = self
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| row.cell.item(cx).map_err(|key| ListError::Value(i, key)))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(json!(Array(items)))
            }
            ListKind::Branches => {
                let names = self
                    .rows
                    .iter()
                    .map(|row| {
                        let Cell::Text(input) = &row.cell else {
                            unreachable!()
                        };
                        input.read(cx).value()
                    })
                    .collect::<Vec<_>>();
                BranchesEditor::names(names.iter().map(SharedString::as_str))
            }
            ListKind::Cases => {
                let cases = self
                    .rows
                    .iter()
                    .map(|row| {
                        let (Some(name), Cell::Expression(input)) = (&row.case_name, &row.cell)
                        else {
                            unreachable!("case rows have a branch name and an expression")
                        };
                        LabelledBranch::new(
                            name.read(cx).value().trim(),
                            input.read(cx).value().to_string(),
                        )
                    })
                    .collect::<Vec<_>>();
                LabelledBranchesEditor::value(&cases)
            }
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = match self.value(cx) {
            Ok(value) => value,
            Err(error) => {
                if let Some(index) = error.index() {
                    self.scroll.scroll_to_item(index);
                    self.rows[index].focus(matches!(error, ListError::Name(_)), window, cx);
                }
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let origins = self
            .rows
            .iter()
            .map(|r| (r.id < self.original_len).then_some(r.id))
            .collect::<Vec<_>>();
        let track = self.kind != ListKind::Array
            && !self.mixed
            && (self.rows.len() != self.original_len
                || self.rows.iter().enumerate().any(|(i, row)| i != row.id)
                || self.field.read(cx).literal.as_ref() != Some(&value));
        let accepted = self.field.update(cx, |field, cx| {
            let value = codec::encode(field.data.parameter, value);
            let accepted =
                field.apply_with_origins(value, track.then_some(origins.as_slice()), window, cx);
            field.expanded = !accepted;
            accepted
        });
        if accepted {
            window.close_dialog(cx);
        } else {
            self.error = Some(ListError::Save);
            cx.notify();
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = Row::new(self.next_id, self.kind, None, window, cx);
        row.focus(true, window, cx);
        self.rows.push(row);
        self.next_id += 1;
        self.error = None;
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn move_row(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from != to && from < self.rows.len() && to < self.rows.len() {
            let row = self.rows.remove(from);
            self.rows.insert(to, row);
            self.error = None;
            self.scroll.scroll_to_item(to);
            cx.notify();
        }
    }

    fn change_type(
        &mut self,
        id: usize,
        kind: ItemType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else {
            return;
        };
        if row.cell.kind() == kind {
            return;
        }
        let current = match &row.cell {
            Cell::Text(input) | Cell::Number(input) => input.read(cx).value().to_string(),
            Cell::Expression(input) => input.read(cx).value().to_string(),
            Cell::Boolean(b) => b.to_string(),
            Cell::Null => String::new(),
        };
        row.cell = match kind {
            ItemType::Text => Cell::new(ArrayItem::Text(current), window, cx),
            ItemType::Number => Cell::Number(Cell::line(current, window, cx)),
            ItemType::Boolean => Cell::Boolean(current == "true"),
            ItemType::Null => Cell::Null,
            ItemType::Expression => Cell::new(ArrayItem::Expression(current), window, cx),
        };
        row.cell.focus(window, cx);
        self.error = None;
        cx.notify();
    }

    fn picker(row: &Row, cx: &Context<Self>) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        let id = row.id;
        let current = row.cell.kind();
        Button::new("item-type")
            .small()
            .w(px(130.))
            .label(cx.global::<Translations>().text(current.label()))
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                let tr = cx.global::<Translations>();
                ItemType::ALL.into_iter().fold(menu, |menu, kind| {
                    let owner = owner.clone();
                    menu.item(
                        PopupMenuItem::new(tr.text(kind.label()))
                            .checked(kind == current)
                            .on_click(move |_, window, cx| {
                                let _ = owner
                                    .update(cx, |list, cx| list.change_type(id, kind, window, cx));
                            }),
                    )
                })
            })
    }

    fn cell(&self, index: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let row = &self.rows[index];
        let tr = cx.global::<Translations>();
        let label = tr.text(match self.kind {
            ListKind::Branches => "editor-branch-name",
            ListKind::Cases => "editor-cases-expression",
            ListKind::Array => row.cell.kind().label(),
        });
        let area = div()
            .id("item-value")
            .test_support()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_1();
        match &row.cell {
            Cell::Text(input) | Cell::Number(input) => {
                area.child(Input::new(input).small().aria_label(label))
            }
            Cell::Boolean(value) => area.child(
                Checkbox::new("item-bool")
                    .checked(*value)
                    .accessibility_label(label)
                    .on_change(cx.listener(move |list, checked: &bool, _, cx| {
                        list.rows[index].cell = Cell::Boolean(*checked);
                        cx.notify();
                    })),
            ),
            Cell::Null => area,
            Cell::Expression(input) => {
                let title = tr.text("editor-param-expand");
                let height = px(26.);
                let target = input.clone();
                let paste = target.clone();
                let paste_title = label.clone();
                area.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(height)
                        .overflow_hidden()
                        .rounded_md()
                        .bg(cx.theme().info.opacity(0.08))
                        .capture_action(|_: &Enter, _, cx| cx.stop_propagation())
                        .capture_action(|_: &IndentInline, window, cx| {
                            window.focus_next(cx);
                            cx.stop_propagation();
                        })
                        .capture_action(|_: &OutdentInline, window, cx| {
                            window.focus_prev(cx);
                            cx.stop_propagation();
                        })
                        .child(
                            Editor::new(input)
                                .aria_label(label.clone())
                                .small()
                                .appearance(false)
                                .h(height)
                                .line_height(height)
                                .py_0()
                                .on_paste(move |clipboard, window, cx| {
                                    let Some(text) = MultilineEditor::pasted_text(clipboard) else {
                                        return false;
                                    };
                                    MultilineEditor::expand_expression(
                                        &paste,
                                        paste_title.clone(),
                                        Some(&text),
                                        window,
                                        cx,
                                    );
                                    true
                                }),
                        ),
                )
                .child(
                    Button::new("item-expand")
                        .ghost()
                        .small()
                        .label("…")
                        .tooltip(title.clone())
                        .accessibility_label(title)
                        .on_click(move |_, window, cx| {
                            MultilineEditor::expand_expression(
                                &target,
                                label.clone(),
                                None,
                                window,
                                cx,
                            );
                        }),
                )
            }
        }
    }

    fn row(&self, index: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let row = &self.rows[index];
        let tr = cx.global::<Translations>();
        let tool = |id: &'static str, icon: IconName, key: &'static str| {
            let label = tr.text(key);
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .tooltip(label.clone())
                .accessibility_label(label)
        };
        let invalid = self.error.as_ref().and_then(ListError::index) == Some(index);
        let handle = div()
            .id("drag-item")
            .test_support()
            .cursor_grab()
            .px_1()
            .py_1()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(IconName::GripVertical).size_4())
            .on_drag(DraggedRow(index), |row, _, _, cx| {
                cx.new(|_| DraggedRow(row.0))
            });
        div()
            .id(("list-item", row.id))
            .test_support()
            .h_flex()
            .gap_1()
            .w_full()
            .py_1()
            .px_1()
            .rounded_md()
            .when(invalid, |row| row.bg(cx.theme().danger.opacity(0.1)))
            .drag_over::<DraggedRow>(|style, _, _, cx| style.bg(cx.theme().accent))
            .on_drop(
                cx.listener(move |list, drag: &DraggedRow, _, cx| list.move_row(drag.0, index, cx)),
            )
            .child(handle)
            .when(self.kind == ListKind::Array, |el| {
                el.child(Self::picker(row, cx))
            })
            .when_some(row.case_name.as_ref(), |el, name| {
                el.child(
                    div()
                        .id("case-name")
                        .test_support()
                        .w(px(Self::CASE_NAME_WIDTH))
                        .child(
                            Input::new(name)
                                .small()
                                .aria_label(tr.text("editor-branch-name")),
                        ),
                )
            })
            .child(self.cell(index, cx))
            .child(
                tool("move-up", IconName::ArrowUp, "editor-list-up")
                    .disabled(index == 0)
                    .on_click(cx.listener(move |list, _, _, cx| {
                        list.move_row(index, index.saturating_sub(1), cx);
                    })),
            )
            .child(
                tool("move-down", IconName::ArrowDown, "editor-list-down")
                    .disabled(index + 1 == self.rows.len())
                    .on_click(
                        cx.listener(move |list, _, _, cx| list.move_row(index, index + 1, cx)),
                    ),
            )
            .child(
                tool("remove-item", IconName::Trash, "editor-list-remove").on_click(cx.listener(
                    move |list, _, _, cx| {
                        list.rows.remove(index);
                        list.error = None;
                        cx.notify();
                    },
                )),
            )
    }
}

impl Render for ListEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = cx.global::<Translations>();
        div()
            .id("list-editor")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .when(self.mixed, |body| {
                body.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr.text("editor-list-mixed")),
                )
            })
            .when(self.kind == ListKind::Cases, |body| {
                body.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr.text("editor-cases-hint")),
                )
                .when(!self.rows.is_empty(), |body| {
                    body.child(
                        div()
                            .h_flex()
                            .pl_8()
                            .gap_1()
                            .child(
                                div()
                                    .w(px(Self::CASE_NAME_WIDTH))
                                    .child(tr.text("editor-branch-name")),
                            )
                            .child(tr.text("editor-cases-expression")),
                    )
                })
            })
            .child(
                div()
                    .id("list-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .when(self.rows.is_empty(), |el| {
                        el.child(
                            div()
                                .size_full()
                                .flex()
                                .justify_center()
                                .items_center()
                                .italic()
                                .text_color(cx.theme().muted_foreground)
                                .child(tr.text(self.kind.empty())),
                        )
                    })
                    .children((0..self.rows.len()).map(|i| self.row(i, cx)))
                    .vertical_scrollbar(&self.scroll),
            )
            .when_some(self.error.as_ref(), |el, error| {
                el.child(
                    div()
                        .id("list-error")
                        .test_support()
                        .text_color(cx.theme().danger)
                        .child(tr.text(error.message())),
                )
            })
            .child(
                div().child(
                    Button::new("add-item")
                        .small()
                        .icon(Icon::new(IconName::Plus))
                        .label(tr.text(match self.kind {
                            ListKind::Array => "editor-list-add",
                            ListKind::Branches => "editor-branches-add",
                            ListKind::Cases => "editor-cases-add",
                        }))
                        .on_click(cx.listener(|list, _, window, cx| list.add(window, cx))),
                ),
            )
    }
}
