use action_definition::tree::{Node, NodeId};

use super::{ActionRows, HistoryEdit};

impl ActionRows {
    pub(super) fn find_anchor_row(&self) -> Option<usize> {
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

    pub(in crate::script_panel) fn can_delete_selected_actions(&self) -> bool {
        !self.selected.is_empty()
            && self
                .selected
                .iter()
                .all(|&id| self.tree.get_node(id).is_ok_and(Node::can_be_removed))
    }

    pub(in crate::script_panel) fn delete_selected_actions(&mut self) -> bool {
        if !self.can_delete_selected_actions() {
            return false;
        }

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
        self.clear_selection();
        true
    }

    pub(in crate::script_panel) fn can_move_selected_actions(&self, down: bool) -> bool {
        self.tree.can_move_actions_one_step(&self.selected, down)
    }

    pub(in crate::script_panel) fn move_selected_actions(&mut self, down: bool) -> Option<usize> {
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
        let collapsed = self
            .tree
            .toggle_node_collapsed(id)
            .expect("visible node exists");
        self.visible = self.tree.visible_rows();
        if collapsed {
            self.selected
                .retain(|&selected| !self.tree.is_ancestor(id, selected));
            if self
                .anchor
                .is_some_and(|anchor| self.tree.is_ancestor(id, anchor))
            {
                self.anchor = None;
            }
        }
    }
}
