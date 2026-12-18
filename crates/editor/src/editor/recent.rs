use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui_kit::{App, AppContext as _, AsyncWindowContext, Context};
use same_file::Handle;

use super::{ClearRecentScripts, Editor, OpenRecentScript};
use crate::{menubar::MenuBarItem, translations::Translations};

// Resolve aliases off the UI thread, before committing an open or save.
// Keep inaccessible entries, which may be on removable drives.
pub(super) async fn find_aliases(
    path: Option<&Path>,
    candidates: Vec<PathBuf>,
    cx: &AsyncWindowContext,
) -> HashSet<PathBuf> {
    let Some(path) = path.filter(|_| !candidates.is_empty()) else {
        return HashSet::new();
    };
    let path = path.to_owned();
    cx.background_spawn(async move { file_aliases(&path, candidates) })
        .await
}

fn file_aliases(path: &Path, mut candidates: Vec<PathBuf>) -> HashSet<PathBuf> {
    let identity = Handle::from_path(path).ok();
    candidates.retain(|entry| {
        entry == path
            || identity.as_ref().is_some_and(|id| {
                entry.is_file() && Handle::from_path(entry).is_ok_and(|other| other == *id)
            })
    });
    candidates.into_iter().collect()
}

pub(super) struct RecentScripts {
    pub(super) paths: Vec<PathBuf>,
    limit: usize,
}

impl RecentScripts {
    pub(super) fn new(mut paths: Vec<PathBuf>, limit: usize) -> Self {
        paths.truncate(limit);
        Self { paths, limit }
    }

    pub(super) fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        self.paths.truncate(limit);
    }

    fn record(&mut self, path: &Path, aliases: &HashSet<PathBuf>) {
        // TOML cannot represent non-UTF-8 paths in the saved editor state.
        if self.limit == 0 || path.to_str().is_none() {
            return;
        }
        self.paths.retain(|entry| !aliases.contains(entry));
        self.paths.insert(0, path.to_owned());
        self.paths.truncate(self.limit);
    }

    pub(super) fn menu_items(&self, cx: &App) -> Vec<MenuBarItem> {
        let mut items: Vec<_> = self
            .paths
            .iter()
            .map(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let folder = path.parent().unwrap_or(Path::new(""));
                MenuBarItem::literal(
                    format!("{name} — {}", folder.display()),
                    OpenRecentScript { path: path.clone() },
                )
            })
            .collect();
        if !items.is_empty() {
            items.push(MenuBarItem::separator());
            items.push(MenuBarItem::new(
                "editor-menu-file-clear-recent",
                cx.global::<Translations>(),
                ClearRecentScripts,
            ));
        }
        items
    }
}

impl Editor {
    pub(super) fn record_current_script(&self, aliases: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        if let Some(path) = self.script.path() {
            self.recent
                .update(cx, |recent, _| recent.record(path, aliases));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{Path, RecentScripts, file_aliases};

    fn record(recent: &mut RecentScripts, path: &Path) {
        recent.record(path, &file_aliases(path, recent.paths.clone()));
    }

    #[test]
    fn most_recent_alias_replaces_older_names_before_trimming() {
        let dir = tempdir().unwrap();
        let original = dir.path().join("first.actiona");
        let alias = dir.path().join("second.actiona");
        let missing = dir.path().join("missing.actiona");
        fs::write(&original, "").unwrap();
        fs::hard_link(&original, &alias).unwrap();
        let mut recent = RecentScripts::new(vec![original, missing.clone()], 2);
        record(&mut recent, &alias);
        assert_eq!(recent.paths, [alias, missing]);
    }

    #[test]
    fn history_respects_the_current_limit_on_restore_and_after_changes() {
        let a = Path::new("a.actiona");
        let b = Path::new("b.actiona");
        let c = Path::new("c.actiona");
        let mut recent = RecentScripts::new(vec![a.into(), b.into(), c.into()], 2);
        assert_eq!(recent.paths, [a, b]);
        record(&mut recent, c);
        assert_eq!(recent.paths, [c, a]);
        record(&mut recent, a);
        assert_eq!(recent.paths, [a, c]);
        recent.set_limit(1);
        assert_eq!(recent.paths, [a]);
        recent.set_limit(0);
        record(&mut recent, b);
        recent.set_limit(2);
        assert!(recent.paths.is_empty());
    }
}
