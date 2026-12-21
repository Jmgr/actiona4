use action_definition::tree::{DropMode, Error, NodeId};

use super::{ActionDrop, ActionRows, HistoryEdit};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ClipboardCommand {
    Cut,
    Copy,
    Paste,
    Duplicate,
}

impl ActionRows {
    fn paste_target(&self) -> ActionDrop {
        self.find_anchor_row()
            .map_or(ActionDrop::AppendToRoot, |row| {
                ActionDrop::for_row(&self.tree, self.visible[row]).0
            })
    }

    pub(in crate::script_panel) fn can_run_clipboard(&self, command: ClipboardCommand) -> bool {
        if self.filter.is_some() && command != ClipboardCommand::Copy {
            return false;
        }
        match command {
            ClipboardCommand::Cut | ClipboardCommand::Copy => {
                self.selected.iter().any(|&id| self.has_action_sources(id))
            }
            ClipboardCommand::Paste => self.clipboard.as_ref().is_some_and(|clipboard| {
                let (id, mode) = self.paste_target().placement(&self.tree);
                self.tree.can_paste_subtrees(clipboard, id, mode)
            }),
            ClipboardCommand::Duplicate => self.can_delete_selected_actions(),
        }
    }

    pub(in crate::script_panel) fn run_clipboard(
        &mut self,
        command: ClipboardCommand,
    ) -> Result<Option<usize>, Error> {
        if !self.can_run_clipboard(command) {
            return Ok(None);
        }
        match command {
            ClipboardCommand::Cut | ClipboardCommand::Copy => {
                let sources = self.selected_actions();
                let clipboard = self.tree.copy_subtrees(&sources)?;
                if command == ClipboardCommand::Cut {
                    self.edit_tree(|_, tree| {
                        for &id in sources.iter().rev() {
                            tree.remove(id)?;
                        }
                        Ok(Some(((), HistoryEdit::Cut(sources.len()))))
                    })?;
                }
                self.clipboard = Some(clipboard);
                Ok(None)
            }
            ClipboardCommand::Paste => {
                let target = self.paste_target();
                let (id, mode) = target.placement(&self.tree);
                let inserted = self
                    .edit_tree(|rows, tree| {
                        let clipboard =
                            rows.clipboard.as_ref().expect("paste requires a clipboard");
                        let inserted = tree.paste_subtrees(clipboard, id, mode)?;
                        let count = inserted.len();
                        Ok(Some((inserted, HistoryEdit::Paste(count))))
                    })?
                    .expect("paste inserts actions");
                self.reveal_actions(target, &inserted).map(Some)
            }
            ClipboardCommand::Duplicate => self.duplicate_selected_actions().map(Some),
        }
    }

    fn duplicate_selected_actions(&mut self) -> Result<usize, Error> {
        let sources = self.top_level_actions(&self.selected);
        let inserted = self
            .edit_tree(|rows, tree| {
                let mut inserted = Vec::with_capacity(sources.len());
                // Use the original tree to identify runs, even as the draft grows.
                let parent = |id: NodeId| rows.tree.ancestors(id).next();
                for run in sources.chunk_by(|&a, &b| {
                    parent(a) == parent(b) && rows.tree.next_sibling_or_ancestor(a) == Some(b)
                }) {
                    let clipboard = rows.tree.copy_subtrees(run)?;
                    let last = *run.last().expect("nonempty run");
                    inserted.extend(tree.paste_subtrees(&clipboard, last, DropMode::After)?);
                }
                Ok(Some((inserted, HistoryEdit::Duplicate(sources.len()))))
            })?
            .expect("duplicate inserts actions");
        Ok(self.select_inserted(&inserted))
    }
}

#[cfg(test)]
mod tests {
    use action_definition::tree::ActionTree;

    use super::{ActionRows, ClipboardCommand::*, HistoryEdit};
    use crate::{
        script_panel::{EnabledCommand, sample::build_sample_tree, table::FilterScope},
        translations::Translations,
    };

    #[test]
    fn branch_clipboard_includes_hidden_children_once_and_preserves_branches() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        let (yes, click, no, cancel) = (
            rows.visible[1],
            rows.visible[2],
            rows.visible[3],
            rows.visible[4],
        );
        let definition = rows.tree.definition(click).unwrap().unwrap();
        let other = rows.tree.append_new_action(definition, no).unwrap();
        rows.tree.set_node_label(other, "second").unwrap();
        rows.toggle_collapsed(yes);
        rows.toggle_collapsed(cancel);
        let original = rows.visible.clone();
        rows.selected = [no, yes, cancel].into();
        assert!(!rows.can_run_clipboard(Duplicate));
        rows.run_clipboard(Cut).unwrap();
        assert_eq!(rows.history_edit(false), Some(HistoryEdit::Cut(2)));
        for id in [yes, no, cancel] {
            assert!(rows.tree.get_node(id).unwrap().children().is_empty());
        }
        assert!(!rows.can_run_clipboard(Copy));
        assert!(!rows.can_run_clipboard(Cut));
        rows.anchor = Some(cancel);
        let row = rows.run_clipboard(Paste).unwrap().unwrap();
        let first = rows.tree.node_by_label("click_target").unwrap();
        let second = rows.tree.node_by_label("second").unwrap();
        assert_eq!(rows.visible[row], first);
        assert_eq!(rows.selected, [first, second].into());
        assert_eq!(
            rows.tree.get_node(cancel).unwrap().children(),
            [first, second]
        );
        assert_eq!(rows.history_edit(false), Some(HistoryEdit::Paste(2)));
        assert!(rows.restore_history(false));
        assert!(rows.restore_history(false));
        assert_eq!(rows.visible, original);
        assert_eq!(rows.tree.get_node(yes).unwrap().children(), [click]);
        assert!(rows.restore_history(true));
        assert!(rows.restore_history(true));
        assert_eq!(
            rows.tree.get_node(cancel).unwrap().children(),
            [first, second]
        );
    }

    #[test]
    fn filtered_toggle_preserves_independent_settings_and_history() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        let (parent, child) = (rows.visible[0], rows.visible[2]);
        rows.select(2, false, false);
        rows.change_enabled(EnabledCommand::Toggle);
        rows.select(0, false, false);
        rows.change_enabled(EnabledCommand::Toggle);
        assert_eq!(rows.tree.disabled_subtree_root(child), Some(parent));
        rows.change_enabled(EnabledCommand::Toggle);
        assert_eq!(rows.tree.disabled_subtree_root(child), Some(child));

        let translations = Translations::load(Some("en-US")).unwrap();
        rows.set_filter("click", FilterScope::Everything, &translations);
        rows.select_all();
        assert_eq!(rows.enable_target(), Some(true));
        rows.change_enabled(EnabledCommand::Toggle);
        assert_eq!(rows.tree.disabled_subtree_root(child), None);
        assert!(rows.restore_history(false));
        assert_eq!(rows.tree.disabled_subtree_root(child), Some(child));
        assert!(rows.restore_history(true));
        assert_eq!(rows.tree.disabled_subtree_root(child), None);
    }

    #[test]
    fn duplicate_preserves_sibling_groups_and_the_clipboard() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        let (yes, click, scroll) = (rows.visible[1], rows.visible[2], rows.visible[5]);
        rows.select(2, false, false);
        rows.change_enabled(EnabledCommand::Toggle);
        rows.run_clipboard(Copy).unwrap();
        let definition = rows.tree.definition(scroll).unwrap().unwrap();
        let sibling = rows.tree.append_new_action(definition, yes).unwrap();
        let gap = rows.tree.append_new_action(definition, yes).unwrap();
        let last = rows.tree.append_new_action(definition, yes).unwrap();
        rows.rebuild_rows();
        let original = rows.visible.clone();
        rows.selected = [scroll, click, sibling, last].into();
        rows.run_clipboard(Duplicate).unwrap();
        let children = rows.tree.get_node(yes).unwrap().children();
        assert_eq!(children.len(), 7);
        assert!(!rows.tree.get_node(children[2]).unwrap().is_enabled());
        assert_eq!(&children[..2], [click, sibling]);
        assert_eq!(
            rows.tree.node_by_label("click_target_copy"),
            Some(children[2])
        );
        assert_eq!(&children[4..6], [gap, last]);
        let roots = rows.tree.get_node(rows.tree.root()).unwrap().children();
        assert_eq!(roots.len(), 3);
        assert_eq!(roots[1], scroll);
        assert_eq!(
            rows.selected,
            [children[2], children[3], children[6], roots[2]].into()
        );
        assert_eq!(rows.history_edit(false), Some(HistoryEdit::Duplicate(4)));
        assert!(rows.restore_history(false));
        assert_eq!(rows.visible, original);
        rows.clear_selection();
        rows.run_clipboard(Paste).unwrap();
        rows.run_clipboard(Paste).unwrap();
        assert_eq!(rows.visible.len(), original.len() + 2);
        assert!(
            !rows
                .tree
                .get_node(rows.visible[original.len()])
                .unwrap()
                .is_enabled()
        );
        assert_eq!(
            rows.tree.node_by_label("click_target_copy_2"),
            Some(rows.visible[original.len()])
        );
    }

    #[test]
    fn filtered_copy_keeps_redo_and_copies_whole_subtrees_without_duplicates() {
        let mut rows = ActionRows::new(build_sample_tree().unwrap(), &[]);
        let original = rows.visible.clone();
        rows.select(0, false, false);
        rows.run_clipboard(Cut).unwrap();
        assert!(rows.restore_history(false));
        let translations = Translations::load(Some("en-US")).unwrap();
        rows.set_filter("click", FilterScope::Everything, &translations);
        rows.select_all();
        assert_eq!(rows.selected, [original[0], original[2]].into());
        rows.run_clipboard(Copy).unwrap();
        for command in [Cut, Paste, Duplicate] {
            assert!(!rows.can_run_clipboard(command));
            assert_eq!(rows.run_clipboard(command).unwrap(), None);
        }
        assert_eq!(rows.revision(), 0);
        assert!(rows.can_redo());
        rows.replace_tree(ActionTree::default());
        rows.run_clipboard(Paste).unwrap();
        assert_eq!(rows.visible.len(), 5);
        assert_eq!(
            rows.tree.node_by_label("click_target"),
            Some(rows.visible[2])
        );
    }
}
