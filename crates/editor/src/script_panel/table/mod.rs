mod clipboard;
mod columns;
mod context_menu;
mod delegate;
mod filter;
mod history;
mod metadata;
pub mod parameters;
mod selection;

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use action_definition::{
    actions::{ActionDefinition, WithDefinition as _},
    tree::{ActionTree, ClipboardTree, Error, NodeId},
};
use gpui_kit::{App, Pixels, SharedString, component::Icon};

pub use self::clipboard::ClipboardCommand;
pub(super) use self::filter::FilterScope;
use self::{
    columns::{ScriptColumn, localized_action_name},
    filter::ScriptFilter,
    history::{HistoryEdit, TreeHistory},
    metadata::MetadataEditor,
};
use super::action_drop::ActionDrop;
use crate::{
    action_icons::create_action_icon, settings::ScriptColumnLayout, translations::Translations,
};

pub(super) struct ActionRows {
    tree: ActionTree,
    history: TreeHistory,
    document: u64,
    clipboard: Option<ClipboardTree>,
    visible: Vec<NodeId>,
    filter: Option<ScriptFilter>,
    columns: Vec<(ScriptColumn, Pixels)>,
    column_area_width: Pixels,
    body_visible: bool,
    selected: HashSet<NodeId>,
    metadata_editor: Option<MetadataEditor>,
    // Starting point for Shift-click ranges and Up/Down navigation. If absent,
    // use the first selected row in display order, if any.
    anchor: Option<NodeId>,
}

impl ActionRows {
    pub(super) fn new(tree: ActionTree, saved_columns: &[ScriptColumnLayout]) -> Self {
        let visible = tree.visible_rows();
        Self {
            tree,
            history: TreeHistory::default(),
            document: 0,
            clipboard: None,
            visible,
            filter: None,
            columns: ScriptColumn::restore_layout(saved_columns),
            column_area_width: Pixels::ZERO,
            body_visible: false,
            selected: HashSet::new(),
            metadata_editor: None,
            anchor: None,
        }
    }

    pub(super) fn replace_tree(&mut self, tree: ActionTree) {
        self.cancel_metadata_edit();
        self.clear_selection();
        self.history.clear();
        self.document += 1;
        self.filter = None;
        self.visible = tree.visible_rows();
        self.tree = tree;
    }

    pub(super) fn snapshot(&self) -> ActionTree {
        self.tree.clone()
    }

    fn has_action_sources(&self, id: NodeId) -> bool {
        self.tree
            .get_node(id)
            .is_ok_and(|node| node.is_action() || node.has_children())
    }

    fn can_drag_row(&self, id: NodeId) -> bool {
        self.has_action_sources(id)
            || self.selected.contains(&id)
                && self
                    .selected
                    .iter()
                    .any(|&selected| self.has_action_sources(selected))
    }

    pub(super) fn drag_actions(&self, id: NodeId) -> Vec<NodeId> {
        if self.selected.contains(&id) {
            self.selected_actions()
        } else {
            self.collect_actions([id])
        }
    }

    fn selected_actions(&self) -> Vec<NodeId> {
        self.collect_actions(self.selected.iter().copied())
    }

    fn collect_actions(&self, candidates: impl IntoIterator<Item = NodeId>) -> Vec<NodeId> {
        let mut actions = HashSet::new();
        for id in candidates {
            if let Ok(node) = self.tree.get_node(id) {
                if node.is_action() {
                    actions.insert(id);
                } else if node.is_branch() {
                    actions.extend(node.children());
                }
            }
        }

        self.top_level_actions(&actions)
    }

    fn top_level_actions(&self, actions: &HashSet<NodeId>) -> Vec<NodeId> {
        // Moving, copying, or deleting an action already includes its subtree.
        let mut sources: Vec<_> = actions
            .iter()
            .copied()
            .filter(|&id| {
                !self
                    .tree
                    .ancestors(id)
                    .any(|ancestor| actions.contains(&ancestor))
            })
            .collect();
        sources.sort_unstable_by_key(|&id| self.tree.node_row(id).expect("action has a row"));
        sources
    }

    pub(super) fn accepts_action_drop(&self, sources: &[NodeId], target: ActionDrop) -> bool {
        self.filter.is_none() && target.accepts_existing(&self.tree, sources)
    }

    pub(super) fn can_expand_dragged_over_branch(&self, id: NodeId) -> bool {
        self.filter.is_none()
            && self.tree.get_node(id).is_ok_and(|node| {
                node.is_branch() && node.is_collapsed() && !node.children().is_empty()
            })
    }

    pub(super) fn expand_dragged_over_branch(&mut self, id: NodeId) -> bool {
        if !self.can_expand_dragged_over_branch(id) || !self.visible.contains(&id) {
            return false;
        }
        self.toggle_collapsed(id);
        true
    }

    pub(super) fn describe_dragged_action(
        &self,
        id: NodeId,
        cx: &App,
    ) -> Option<(Icon, SharedString)> {
        let node = self.tree.get_node(id).ok()?;
        let definition = node.payload().try_as_action_ref()?.definition();
        let name = localized_action_name(definition, cx.global::<Translations>());
        let name = match node.label() {
            Some(label) => format!("{name} · {label}").into(),
            None => name,
        };
        Some((create_action_icon(definition, cx), name))
    }

    pub(super) fn drop_existing_actions(
        &mut self,
        sources: &[NodeId],
        target: ActionDrop,
        copy: bool,
    ) -> Result<usize, Error> {
        if !self.accepts_action_drop(sources, target) {
            return Err(Error::DropNotAllowed);
        }
        let (id, mode) = target.placement(&self.tree);
        let inserted = self.edit_tree(|rows, tree| {
            if copy {
                let clipboard = rows.tree.copy_subtrees(sources)?;
                let inserted = tree.paste_subtrees(&clipboard, id, mode)?;
                let count = inserted.len();
                return Ok(Some((inserted, HistoryEdit::Copy(count))));
            }

            tree.move_nodes(sources, id, mode)?;
            let changed = rows.tree.rows() != tree.rows()
                || sources
                    .iter()
                    .any(|&id| rows.tree.ancestors(id).next() != tree.ancestors(id).next());
            Ok(changed.then(|| (sources.to_vec(), HistoryEdit::Move(sources.len()))))
        })?;
        self.reveal_actions(target, inserted.as_deref().unwrap_or(sources))
    }

    pub(super) fn insert_action(
        &mut self,
        definition: &ActionDefinition,
        target: ActionDrop,
    ) -> Result<usize, Error> {
        if self.filter.is_some() {
            return Err(Error::DropNotAllowed);
        }
        let (id, mode) = target.placement(&self.tree);
        let inserted = self
            .edit_tree(|_, tree| {
                let inserted = tree.place_new_action(definition, id, mode)?;
                Ok(Some((inserted, HistoryEdit::Insert)))
            })?
            .expect("inserting an action creates a node");
        self.reveal_actions(target, &[inserted])
    }

    fn reveal_actions(&mut self, target: ActionDrop, inserted: &[NodeId]) -> Result<usize, Error> {
        if let ActionDrop::AppendToBranch(branch) = target {
            self.tree.set_node_collapsed(branch, false)?;
        }
        Ok(self.select_inserted(inserted))
    }

    fn select_inserted(&mut self, inserted: &[NodeId]) -> usize {
        self.visible = self.tree.visible_rows();
        self.selected = inserted.iter().copied().collect();
        self.anchor = inserted.first().copied();
        self.find_anchor_row().expect("inserted action is visible")
    }
}
