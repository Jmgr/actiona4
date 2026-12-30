use action_definition::tree::{Node, NodeId};

use super::{ActionRows, HistoryEdit};
use crate::script_panel::EnabledCommand;

impl ActionRows {
    pub(in crate::script_panel) fn find_anchor_row(&self) -> Option<usize> {
        self.anchor
            .and_then(|anchor| self.visible.iter().position(|&id| id == anchor))
            .or_else(|| {
                if self.selected.is_empty() {
                    return None;
                }
                self.visible
                    .iter()
                    .position(|id| self.selected.contains(id))
            })
    }

    pub(super) fn select(&mut self, row_ix: usize, toggle: bool, range: bool) {
        let id = self.visible[row_ix];
        let is_action = |id| {
            self.tree
                .get_node(id)
                .expect("visible node exists")
                .is_action()
        };
        let action = is_action(id);
        if (range || toggle)
            && self
                .selected
                .iter()
                .next()
                .is_some_and(|&selected| is_action(selected) != action)
        {
            return;
        }

        if range && let Some(anchor) = self.find_anchor_row() {
            let start = anchor.min(row_ix);
            let end = anchor.max(row_ix);
            self.anchor = Some(self.visible[anchor]);
            if !toggle {
                self.selected.clear();
            }
            self.selected.extend(
                self.visible[start..=end]
                    .iter()
                    .copied()
                    .filter(|&id| is_action(id) == action),
            );
        } else if toggle {
            if self.selected.remove(&id) {
                if self.anchor == Some(id) {
                    self.anchor = None;
                }
            } else {
                self.selected.insert(id);
                self.anchor = Some(id);
            }
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.anchor = Some(id);
        }
    }

    pub(in crate::script_panel) fn select_adjacent(&mut self, down: bool) -> Option<usize> {
        let count = self.visible.len();
        if count == 0 {
            return None;
        }
        let next = match self.find_anchor_row() {
            Some(index) if down => (index + 1) % count,
            Some(index) => index.checked_sub(1).unwrap_or(count - 1),
            None => 0,
        };
        self.select(next, false, false);
        Some(next)
    }

    pub(in crate::script_panel) fn clear_selection(&mut self) -> bool {
        let changed = !self.selected.is_empty() || self.anchor.is_some();
        self.selected.clear();
        self.anchor = None;
        changed
    }

    pub(in crate::script_panel) fn enable_target(&self) -> Option<bool> {
        (!self.selected.is_empty()).then(|| {
            self.selected.iter().any(|&id| {
                !self
                    .tree
                    .get_node(id)
                    .expect("selected node exists")
                    .is_enabled()
            })
        })
    }

    fn enabled_targets(&self, command: EnabledCommand) -> Box<dyn Iterator<Item = NodeId> + '_> {
        if matches!(command, EnabledCommand::All(_)) {
            // The first row is the hidden script root.
            Box::new(self.tree.rows().iter().skip(1).copied())
        } else {
            Box::new(self.selected.iter().copied())
        }
    }

    pub(in crate::script_panel) fn can_change_enabled(&self, command: EnabledCommand) -> bool {
        match command {
            EnabledCommand::Toggle | EnabledCommand::InvertSelection => !self.selected.is_empty(),
            EnabledCommand::All(enabled) | EnabledCommand::Selection(enabled) => self
                .enabled_targets(command)
                .any(|id| self.tree.get_node(id).expect("target exists").is_enabled() != enabled),
        }
    }

    pub(in crate::script_panel) fn change_enabled(&mut self, command: EnabledCommand) {
        if !self.can_change_enabled(command) {
            return;
        }
        let target = match command {
            EnabledCommand::Toggle => self.enable_target(),
            EnabledCommand::All(enabled) | EnabledCommand::Selection(enabled) => Some(enabled),
            EnabledCommand::InvertSelection => None,
        };
        self.edit_tree(|rows, tree| {
            for id in rows.enabled_targets(command) {
                let enabled = match target {
                    Some(enabled) => enabled,
                    None => !rows.tree.get_node(id)?.is_enabled(),
                };
                tree.set_node_enabled(id, enabled)?;
            }
            let edit = target.map_or(HistoryEdit::InvertEnabled, HistoryEdit::SetEnabled);
            Ok(Some(((), edit)))
        })
        .expect("target nodes can be updated");
    }

    pub(in crate::script_panel) fn can_delete_selected_actions(&self) -> bool {
        self.filter.is_none()
            && !self.selected.is_empty()
            && self
                .selected
                .iter()
                .all(|&id| self.tree.get_node(id).is_ok_and(Node::can_be_removed))
    }

    pub(in crate::script_panel) fn delete_selected_actions(&mut self) -> bool {
        if !self.can_delete_selected_actions() {
            return false;
        }

        let first = self
            .visible
            .iter()
            .position(|id| self.selected.contains(id))
            .expect("selected actions are visible");
        self.edit_tree(|rows, tree| {
            let actions = rows.top_level_actions(&rows.selected);
            let count = actions.len();
            for id in actions.into_iter().rev() {
                tree.remove(id)?;
            }
            Ok(Some(((), HistoryEdit::Delete(count))))
        })
        .expect("selected actions can be removed");
        if self
            .metadata_editor
            .as_ref()
            .is_some_and(|editor| self.tree.get_node(editor.node_id).is_err())
        {
            self.cancel_metadata_edit();
        }
        // The first removed row is where the remaining rows close the gap.
        // Skip branch headings, falling back to the previous action at the end.
        let next = (first..self.visible.len())
            .chain((0..first).rev())
            .find(|&row| {
                self.tree
                    .get_node(self.visible[row])
                    .is_ok_and(Node::is_action)
            });
        if let Some(row) = next {
            self.select(row, false, false);
        } else {
            self.clear_selection();
        }
        true
    }

    pub(in crate::script_panel) fn can_move_selected_actions(&self, down: bool) -> bool {
        self.filter.is_none() && self.tree.can_move_actions_one_step(&self.selected, down)
    }

    pub(in crate::script_panel) fn move_selected_actions(&mut self, down: bool) -> Option<usize> {
        if self.filter.is_some() {
            return None;
        }
        self.edit_tree(|rows, tree| {
            let count = tree.move_actions_one_step_with_count(&rows.selected, down);
            Ok((count > 0).then_some(((), HistoryEdit::Move(count))))
        })
        .expect("moving actions one step is infallible")?;
        self.find_anchor_row()
    }

    pub(in crate::script_panel) fn select_all(&mut self) {
        self.selected = self.iter_selection_kind().collect();
    }

    pub(in crate::script_panel) fn invert_selection(&mut self) {
        self.selected = self
            .iter_selection_kind()
            .filter(|id| !self.selected.contains(id))
            .collect();
        self.anchor = None;
    }

    fn iter_selection_kind(&self) -> impl Iterator<Item = NodeId> + '_ {
        let is_action = |id| {
            self.tree
                .get_node(id)
                .expect("visible node exists")
                .is_action()
        };
        let select_actions = self.selected.iter().next().is_none_or(|&id| is_action(id));
        self.visible
            .iter()
            .copied()
            .filter(move |&id| is_action(id) == select_actions)
    }

    pub(in crate::script_panel) fn set_active_row_collapsed(&mut self, collapsed: bool) {
        let Some(row) = self.find_anchor_row() else {
            return;
        };
        let id = self.visible[row];
        let node = self.tree.get_node(id).expect("visible node exists");
        if !node.children().is_empty() && node.is_collapsed() != collapsed {
            self.toggle_collapsed(id);
        }
    }

    pub(super) fn toggle_collapsed(&mut self, id: NodeId) {
        if self.filter.is_some() {
            return;
        }
        self.tree
            .toggle_node_collapsed(id)
            .expect("visible node exists");
        self.rebuild_rows();
    }
}
