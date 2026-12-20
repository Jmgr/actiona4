use action_definition::{
    TranslationKey,
    actions::{ActionDefinition, ActionInstance, WithDefinition as _},
    tree::{ActionTree, BranchKind, NodeId, NodePayload, Static},
};
use gpui_kit::{Pixels, SharedString, component::table, px};
use table::Column;

use super::{ActionRows, metadata::metadata_preview};
use crate::{
    script_panel::summary::{action_summary, input_summary},
    settings::ScriptColumnLayout,
    translations::Translations,
};

impl ActionRows {
    pub(super) fn reset_column_layout(&mut self) {
        self.columns = ScriptColumn::restore_layout(&[]);
    }

    pub(in crate::script_panel) fn collect_column_layout(&self) -> Vec<ScriptColumnLayout> {
        self.columns
            .iter()
            .map(|(column, width)| ScriptColumnLayout {
                key: column.properties().0.to_owned(),
                width: (*width).into(),
            })
            .collect()
    }

    pub(super) fn displayed_column_width(&self, index: usize) -> Pixels {
        let (_, width) = self.columns[index];
        if index + 1 == self.columns.len() {
            let leading_width: Pixels = self.columns[..index].iter().map(|(_, width)| *width).sum();
            width.max(self.column_area_width - leading_width)
        } else {
            width
        }
    }

    pub(in crate::script_panel) fn update_column_widths(&mut self, widths: &[Pixels]) {
        let last_index = self.columns.len() - 1;
        let last_displayed_width = self.displayed_column_width(last_index);
        let max_width = Column::default().max_width;

        for (index, ((_, width), &resized)) in self.columns.iter_mut().zip(widths).enumerate() {
            // GPUI reports every displayed width, including any extra space
            // assigned to the last column before the drag.
            if index != last_index || resized != last_displayed_width {
                *width = resized.min(max_width);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ScriptColumn {
    Label,
    ActionType,
    Summary,
    Comment,
}

impl ScriptColumn {
    pub(super) fn restore_layout(saved_columns: &[ScriptColumnLayout]) -> Vec<(Self, Pixels)> {
        let mut remaining = vec![Self::Label, Self::ActionType, Self::Summary, Self::Comment];
        let limits = Column::default();
        let mut columns = Vec::with_capacity(remaining.len());
        for saved in saved_columns {
            if let Some(index) = remaining
                .iter()
                .position(|column| column.properties().0 == saved.key)
            {
                let column = remaining.remove(index);
                let width = if saved.width.is_finite() && saved.width > 0. {
                    px(saved.width).clamp(limits.min_width, limits.max_width)
                } else {
                    column.properties().1
                };
                columns.push((column, width));
            }
        }
        columns.extend(
            remaining
                .into_iter()
                .map(|column| (column, column.properties().1)),
        );
        columns
    }

    pub(super) const fn properties(self) -> (&'static str, Pixels) {
        match self {
            Self::Label => ("editor-script-label", px(120.)),
            Self::ActionType => ("editor-script-type", px(200.)),
            Self::Summary => ("editor-script-parameters", px(230.)),
            Self::Comment => ("editor-script-comment", px(200.)),
        }
    }

    pub(super) fn text(
        self,
        tree: &ActionTree,
        id: NodeId,
        translations: &Translations,
    ) -> SharedString {
        let node = tree.get_node(id).expect("row exists");
        if let NodePayload::Static(Static::Branch(BranchKind::Named(name))) = node.payload()
            && let Ok(index) = name.parse::<usize>()
            && let Some(parent) = tree.ancestors(id).next()
            && let Some(ActionInstance::Or(group)) = tree
                .get_node(parent)
                .ok()
                .and_then(|n| n.payload().try_as_action_ref())
            && let Some(input) = group.inputs.get(index)
        {
            match self {
                Self::ActionType => return translations.input_name(index, input.definition()),
                Self::Summary => {
                    return input_summary(input, translations).into();
                }
                _ => {}
            }
        }
        match self {
            Self::Label => metadata_preview(node.label()),
            Self::Comment => metadata_preview(node.comment()),
            Self::ActionType => match node.payload() {
                NodePayload::Action(action) => {
                    localized_action_name(action.definition(), translations)
                }
                NodePayload::Static(Static::Branch(BranchKind::Named(name))) => name.clone().into(),
                NodePayload::Static(Static::Branch(kind)) => {
                    let name = kind.get_variant_name();
                    translations
                        .resolve(TranslationKey::with_attribute("editor-branch", name))
                        .map_or_else(|| name.into(), SharedString::from)
                }
                NodePayload::Static(Static::Root) => unreachable!("root is hidden"),
            },
            Self::Summary => node
                .payload()
                .try_as_action_ref()
                .and_then(|action| action_summary(action, translations))
                .unwrap_or_default()
                .into(),
        }
    }
}

pub(super) fn localized_action_name(
    definition: &ActionDefinition,
    translations: &Translations,
) -> SharedString {
    translations
        .resolve(definition.name)
        .map_or_else(|| definition.id.into(), SharedString::from)
}
