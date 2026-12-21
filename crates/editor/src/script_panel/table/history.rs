use std::{collections::VecDeque, mem};

use action_definition::{
    TranslationKey,
    tree::{ActionTree, Error},
};
use fluent::FluentArgs;
use gpui_kit::SharedString;

use super::ActionRows;
use crate::{settings::DEFAULT_UNDO_HISTORY_LIMIT, translations::Translations};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::script_panel) enum HistoryEdit {
    Insert,
    Move(usize),
    Copy(usize),
    Cut(usize),
    Paste(usize),
    Duplicate(usize),
    Delete(usize),
    SetEnabled(bool),
    InvertEnabled,
    EditLabel,
    EditComment,
    EditParameter,
}

impl HistoryEdit {
    pub(in crate::script_panel) fn menu_label(
        self,
        redo: bool,
        translations: &Translations,
    ) -> Option<SharedString> {
        let (message, count) = match self {
            Self::Insert => ("editor-history-insert", None),
            Self::Move(count) => ("editor-history-move", Some(count)),
            Self::Copy(count) => ("editor-history-copy", Some(count)),
            Self::Cut(count) => ("editor-history-cut", Some(count)),
            Self::Paste(count) => ("editor-history-paste", Some(count)),
            Self::Duplicate(count) => ("editor-history-duplicate", Some(count)),
            Self::Delete(count) => ("editor-history-delete", Some(count)),
            Self::InvertEnabled => ("editor-history-invert-enabled", None),
            Self::SetEnabled(true) => ("editor-history-enable", None),
            Self::SetEnabled(false) => ("editor-history-disable", None),
            Self::EditLabel => ("editor-history-edit-label", None),
            Self::EditParameter => ("editor-history-edit-parameter", None),
            Self::EditComment => ("editor-history-edit-comment", None),
        };
        let mut args = FluentArgs::new();
        if let Some(count) = count {
            args.set("count", count);
        }
        let description =
            translations.resolve_with_args(TranslationKey::new(message), Some(&args))?;
        let mut args = FluentArgs::new();
        args.set("edit", description);
        let command = if redo {
            "editor-menu-edit-redo"
        } else {
            "editor-menu-edit-undo"
        };
        translations
            .resolve_with_args(
                TranslationKey::with_attribute(command, "history-label"),
                Some(&args),
            )
            .map(SharedString::from)
    }
}

struct HistoryEntry {
    revision: u64,
    tree: ActionTree,
    edit: HistoryEdit,
}

pub(super) struct TreeHistory {
    revision: u64,
    // Never rewind this counter on undo, even when replacing the redo branch.
    last_revision: u64,
    undo: VecDeque<HistoryEntry>,
    redo: VecDeque<HistoryEntry>,
    limit: usize,
}

impl Default for TreeHistory {
    fn default() -> Self {
        Self {
            revision: 0,
            last_revision: 0,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            limit: DEFAULT_UNDO_HISTORY_LIMIT,
        }
    }
}

impl TreeHistory {
    pub(super) const fn enabled(&self) -> bool {
        self.limit > 0
    }
    pub(super) fn clear(&mut self) {
        *self = Self {
            limit: self.limit,
            ..Self::default()
        };
    }

    fn trim(&mut self) {
        let excess = (self.undo.len() + self.redo.len()).saturating_sub(self.limit);
        // Keep the most recent undo steps first when lowering the limit.
        let discard_redo = excess.min(self.redo.len());
        self.redo.drain(..discard_redo);
        self.undo.drain(..excess - discard_redo);
    }

    fn record(&mut self, previous: HistoryEntry) {
        self.last_revision += 1;
        self.revision = self.last_revision;
        self.redo.clear();
        if self.limit > 0 {
            self.undo.push_back(previous);
            self.trim();
        }
    }
}

impl ActionRows {
    pub(in crate::script_panel) const fn revision(&self) -> u64 {
        self.history.revision
    }

    /// Commits the draft only when the edit returns a change.
    pub(super) fn edit_tree<T>(
        &mut self,
        edit: impl FnOnce(&Self, &mut ActionTree) -> Result<Option<(T, HistoryEdit)>, Error>,
    ) -> Result<Option<T>, Error> {
        let mut draft = self.tree.clone();
        let Some((result, edit)) = edit(self, &mut draft)? else {
            return Ok(None);
        };
        self.history.record(HistoryEntry {
            revision: self.history.revision,
            tree: mem::replace(&mut self.tree, draft),
            edit,
        });
        self.rebuild_rows();
        Ok(Some(result))
    }

    pub(in crate::script_panel) fn set_undo_history_limit(&mut self, limit: usize) {
        self.history.limit = limit;
        self.history.trim();
    }

    pub(in crate::script_panel) fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub(in crate::script_panel) fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub(in crate::script_panel) fn history_edit(&self, redo: bool) -> Option<HistoryEdit> {
        let history = if redo {
            &self.history.redo
        } else {
            &self.history.undo
        };
        history.back().map(|entry| entry.edit)
    }

    pub(in crate::script_panel) fn restore_history(&mut self, redo: bool) -> bool {
        let (source, destination) = if redo {
            (&mut self.history.redo, &mut self.history.undo)
        } else {
            (&mut self.history.undo, &mut self.history.redo)
        };
        let Some(mut restored) = source.pop_back() else {
            return false;
        };
        // Keep the current expansion state of nodes present in both versions.
        for &id in self.tree.rows() {
            let node = self.tree.get_node(id).expect("row node exists");
            let _ = restored.tree.set_node_collapsed(id, node.is_collapsed());
        }
        mem::swap(&mut self.history.revision, &mut restored.revision);
        mem::swap(&mut self.tree, &mut restored.tree);
        destination.push_back(restored);
        self.rebuild_rows();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{HistoryEdit, Translations};

    #[test]
    fn localizes_undo_and_redo_labels_with_edit_counts() {
        for (locale, redo, edit, expected) in [
            (
                "en-US",
                false,
                HistoryEdit::Move(6),
                "Undo moving 6 actions",
            ),
            ("en-US", true, HistoryEdit::Move(6), "Redo moving 6 actions"),
            (
                "en-US",
                false,
                HistoryEdit::Move(1),
                "Undo moving an action",
            ),
            (
                "fr-FR",
                false,
                HistoryEdit::Move(6),
                "Annuler le déplacement de 6 actions",
            ),
            (
                "fr-FR",
                true,
                HistoryEdit::EditComment,
                "Rétablir la modification d’un commentaire",
            ),
        ] {
            let translations = Translations::load(Some(locale)).unwrap();
            let label = edit.menu_label(redo, &translations).unwrap();
            assert_eq!(label.replace(['\u{2068}', '\u{2069}'], ""), expected);
        }
    }
}
