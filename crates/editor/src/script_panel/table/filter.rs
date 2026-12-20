use action_definition::tree::{ActionTree, NodeId};

use super::{ActionRows, ScriptColumn};
use crate::translations::Translations;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::script_panel) enum FilterScope {
    #[default]
    Everything,
    Label,
    ActionName,
    Summary,
    Comment,
}

impl FilterScope {
    const fn columns(self) -> &'static [ScriptColumn] {
        use ScriptColumn::{ActionType, Comment, Label, Summary};
        match self {
            Self::Everything => &[Label, ActionType, Summary, Comment],
            Self::Label => &[Label],
            Self::ActionName => &[ActionType],
            Self::Summary => &[Summary],
            Self::Comment => &[Comment],
        }
    }
}

pub(super) struct ScriptFilter {
    scope: FilterScope,
    query: String,
    translations: Translations,
    // Keep individual fields separate so a query cannot match across columns.
    index: Vec<(NodeId, Vec<String>)>,
}

fn normalize(text: &str) -> String {
    let mut text = text.to_lowercase();
    // Fluent surrounds interpolated values with invisible directional isolates.
    text.retain(|c| !matches!(c, '\u{2068}' | '\u{2069}'));
    text
}

impl ScriptFilter {
    fn reindex(&mut self, tree: &ActionTree) {
        self.index.clear();
        for &id in tree.rows().iter().skip(1) {
            let node = tree.get_node(id).expect("row node exists");
            let fields = self
                .scope
                .columns()
                .iter()
                .map(|column| match column {
                    ScriptColumn::Label => normalize(node.label().unwrap_or_default()),
                    ScriptColumn::Comment => normalize(node.comment().unwrap_or_default()),
                    _ => normalize(&column.text(tree, id, &self.translations)),
                })
                .collect();
            self.index.push((id, fields));
        }
    }

    fn matches(&self) -> Vec<NodeId> {
        self.index
            .iter()
            .filter_map(|(id, fields)| {
                fields
                    .iter()
                    .any(|text| text.contains(&self.query))
                    .then_some(*id)
            })
            .collect()
    }
}

impl ActionRows {
    pub(in crate::script_panel) fn set_filter(
        &mut self,
        query: &str,
        scope: FilterScope,
        translations: &Translations,
    ) -> bool {
        let query = normalize(query.trim());
        if query.is_empty() {
            if self.filter.take().is_none() {
                return false;
            }
        } else if let Some(filter) = &mut self.filter
            && filter.scope == scope
        {
            if query == filter.query {
                return false;
            }
            filter.query = query;
            self.visible = filter.matches();
            self.retain_visible_selection();
            return true;
        } else {
            self.filter = Some(ScriptFilter {
                scope,
                query,
                translations: translations.clone(),
                index: Vec::new(),
            });
        }
        self.rebuild_rows();
        true
    }

    pub(in crate::script_panel) fn update_filter_locale(&mut self, translations: &Translations) {
        if let Some(filter) = &mut self.filter {
            filter.translations = translations.clone();
            self.rebuild_rows();
        }
    }

    pub(super) fn rebuild_rows(&mut self) {
        self.visible = if let Some(filter) = &mut self.filter {
            filter.reindex(&self.tree);
            filter.matches()
        } else {
            self.tree.visible_rows()
        };
        self.retain_visible_selection();
    }

    fn retain_visible_selection(&mut self) {
        if !self.selected.is_empty() {
            self.selected = self
                .visible
                .iter()
                .copied()
                .filter(|id| self.selected.contains(id))
                .collect();
        }
        if self.anchor.is_some_and(|id| !self.visible.contains(&id)) {
            self.anchor = None;
        }
    }

    pub(in crate::script_panel) fn reveal_result(&mut self) -> Option<usize> {
        self.filter.as_ref()?;
        let id = self.visible[self.find_anchor_row()?];
        let ancestors: Vec<_> = self
            .tree
            .ancestors(id)
            .take_while(|&id| id != self.tree.root())
            .collect();
        for ancestor in ancestors {
            self.tree
                .set_node_collapsed(ancestor, false)
                .expect("ancestor exists");
        }
        self.filter = None;
        self.visible = self.tree.visible_rows();
        let row = self.visible.iter().position(|&candidate| candidate == id)?;
        self.select(row, false, false);
        Some(row)
    }
}
