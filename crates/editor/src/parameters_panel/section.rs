use std::collections::HashMap;

use action_definition::{TranslationKey, parameters::ParameterSection};
use fluent::FluentArgs;
use gpui_kit::{
    App, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    assets::IconName,
    base::{AccordionTrigger, StyledExt as _},
    component::{ActiveTheme as _, Icon, collapsible::Collapsible, tooltip::Tooltip},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::Field;
use crate::{description_tooltip::DescriptionTooltip, translations::Translations};

struct Row<'a> {
    entity: &'a Entity<Field>,
    name: SharedString,
    clipped: bool,
}

pub(super) struct FieldGrid<'a> {
    fields: Vec<Row<'a>>,
    label_width: Pixels,
    modified: usize,
}

impl<'a> FieldGrid<'a> {
    pub fn content<F>(
        fields: &'a [Entity<Field>],
        action: &'static str,
        expanded: &HashMap<(&'static str, ParameterSection), bool>,
        on_toggle: impl Fn((&'static str, ParameterSection)) -> F,
        window: &Window,
        cx: &App,
    ) -> gpui_kit::Div
    where
        F: Fn(&bool, &mut Window, &mut App) + 'static,
    {
        let tr = cx.global::<Translations>();
        let sections = FieldGrid::group(fields, window, cx);
        let empty = fields
            .first()
            .is_none_or(|f| !matches!(f.read(cx).target, super::field::FieldTarget::Input(_)))
            && sections
                .iter()
                .all(|(kind, _)| *kind == Some(ParameterSection::Timing));
        let mut content = div().w_full().when(empty, |content| {
            content.child(
                div()
                    .italic()
                    .mb_2()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr.text("editor-param-none")),
            )
        });
        for (index, (kind, grid)) in sections.into_iter().enumerate() {
            let Some(kind) = kind else {
                content = content.child(grid.render(window, cx));
                continue;
            };
            let key = (action, kind);
            let open = expanded
                .get(&key)
                .copied()
                .unwrap_or(kind != ParameterSection::Advanced);
            let toggle = on_toggle(key);
            content = content.child(grid.render_section(
                kind,
                open,
                index > 0 || empty,
                toggle,
                window,
                cx,
            ));
        }
        content
    }

    pub fn group(
        fields: &'a [Entity<Field>],
        window: &Window,
        cx: &App,
    ) -> Vec<(Option<ParameterSection>, Self)> {
        let mut sections: Vec<(Option<ParameterSection>, Self)> = Vec::new();
        // Include closed sections so expanding one never moves the other inputs.
        let mut style = window.text_style();
        style.font_weight = FontWeight::MEDIUM;
        let size = window.rem_size() * 0.875;
        let limit = px(144.);
        let mut label_width = px(0.);
        for entity in fields {
            let field = entity.read(cx);
            let name = field.name(cx);
            let width = window
                .text_system()
                .shape_line(name.clone(), size, &[style.to_run(name.len())], None)
                .width
                .ceil();
            label_width = label_width.max(width.min(limit));
            let kind = field.data.parameter.section;
            let (_, grid) = if let Some(entry) = sections.iter_mut().find(|(key, _)| *key == kind) {
                entry
            } else {
                sections.push_mut((
                    kind,
                    Self {
                        fields: Vec::new(),
                        label_width,
                        modified: 0,
                    },
                ))
            };
            grid.fields.push(Row {
                entity,
                name,
                clipped: width > limit,
            });
            grid.modified += usize::from(field.data.modified);
        }
        for (_, grid) in &mut sections {
            grid.label_width = label_width;
        }
        // Stable ordering preserves both declaration order and custom section order.
        sections.sort_by_key(|(kind, _)| match kind {
            None => 0,
            Some(ParameterSection::Custom(_)) => 1,
            Some(ParameterSection::Advanced) => 2,
            Some(ParameterSection::Timing) => 3,
        });
        sections
    }

    pub fn render_section(
        self,
        kind: ParameterSection,
        open: bool,
        separator: bool,
        toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
        window: &Window,
        cx: &App,
    ) -> Collapsible {
        let tr = cx.global::<Translations>();
        let key = kind.name().id;
        let muted = cx.theme().muted_foreground;
        let trigger = AccordionTrigger::new(key)
            .open(open)
            .on_change(move |open, _, window, cx| toggle(&open, window, cx))
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .py_1p5()
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().muted))
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size_4()
                .text_color(muted),
            )
            .child(div().font_semibold().child(tr.text(key)))
            .when(self.modified > 0, |row| {
                let args = FluentArgs::from_iter([("count", self.modified)]);
                let count =
                    tr.resolve_with_args(TranslationKey::new("editor-param-modified"), Some(&args));
                row.child(
                    div()
                        .id("modified")
                        .test_support()
                        .ml_1()
                        .text_color(muted)
                        .child(count.unwrap_or_default().into_owned()),
                )
            });
        let mut section = Collapsible::new().open(open).w_full().child(trigger);
        if separator {
            section = section.mt_1().border_t_1().border_color(cx.theme().border);
        }
        if open {
            section = section.content(self.render(window, cx));
        }
        section
    }

    pub fn render(self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let mut grid = div()
            .grid()
            .grid_cols_max_content(2)
            .items_center()
            .gap_x(px(6.))
            .gap_y(px(8.))
            .pt_1()
            .pb_2()
            .w_full();
        for (
            row,
            Row {
                entity,
                name,
                clipped,
            },
        ) in (1..).zip(self.fields)
        {
            let field = entity.read(cx);
            let tooltip =
                DescriptionTooltip::parameter(field.data.parameter, field.editor.hint()).builder();
            let label = div()
                .id(("param-label", entity.entity_id()))
                .row_start(row)
                .col_start(1)
                .font_medium()
                .w(self.label_width)
                .truncate()
                .child(name.clone())
                .when(clipped, |label| {
                    label.tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
                })
                .when(field.data.disabled, |label| label.opacity(0.5));
            grid = grid.child(label).child(
                div()
                    .id(("param-input", entity.entity_id()))
                    .tooltip(tooltip)
                    .row_start(row)
                    .col_start(2)
                    .min_w_0()
                    // Fill the space left by the content-sized label track.
                    .w(window.viewport_size().width)
                    .max_w_full()
                    .child(entity.clone()),
            );
        }
        grid
    }
}
