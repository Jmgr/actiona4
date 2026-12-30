use std::{
    collections::HashSet,
    io, mem,
    path::{Path, PathBuf},
};

use async_compat::Compat;
use file_format::{
    Script,
    database::{self, CopyProgress},
    script::{Error, SaveProgress},
};
use futures::future::join;
use gpui_kit::{
    App, AppContext as _, AsyncWindowContext, Context, PromptButton, PromptLevel, Result,
    SharedString, TaskExt, WeakEntity, Window,
};
use humansize::{BINARY, SizeFormatter};
use tokio::{sync::mpsc, task::spawn_blocking};

use super::{Editor, open::Replacement, recent::find_aliases};
use crate::{script::save_metadata, translations::Translations};

pub(super) enum NextAction {
    Quit,
    Replace(Box<Replacement>),
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum SaveMode {
    Save,
    SaveAs,
    CopyAs,
}

pub(super) struct PendingSave {
    // The task owns the Script until the write completes.
    original_path: Option<PathBuf>,
    progress: Option<SaveProgress>,
    after: Option<NextAction>,
}

fn copy_status(tr: &Translations, copy: &CopyProgress) -> SharedString {
    format!(
        "{} {} / {}",
        tr.text("editor-save-copying"),
        SizeFormatter::new(copy.copied_bytes, BINARY),
        SizeFormatter::new(copy.total_bytes, BINARY),
    )
    .into()
}

impl Editor {
    pub(super) fn modified(&self, cx: &App) -> bool {
        self.script_panel.read(cx).revision(cx) != self.saved_revision
    }

    pub(super) fn update_title(&self, window: &mut Window, cx: &App) {
        window.set_window_title(&self.title(cx));
    }

    pub(super) fn title(&self, cx: &App) -> String {
        let path = self
            .pending_save
            .as_ref()
            .map_or_else(|| self.script.path(), |save| save.original_path.as_deref());
        let name = path.and_then(Path::file_name).map_or_else(
            || {
                cx.global::<Translations>()
                    .text("editor-untitled")
                    .to_string()
            },
            |name| name.to_string_lossy().into_owned(),
        );
        let mark = if self.modified(cx) { "*" } else { "" };
        format!("{mark}{name} — Actiona 4")
    }

    pub(super) fn file_status(&self, cx: &App) -> SharedString {
        let tr = cx.global::<Translations>();
        match self
            .pending_save
            .as_ref()
            .and_then(|save| save.progress.as_ref())
        {
            Some(SaveProgress::Serializing) => tr.text("editor-save-preparing"),
            Some(SaveProgress::Copying(copy)) => copy_status(tr, copy),
            Some(SaveProgress::Writing) => tr.text("editor-save-writing"),
            None if self.opening => tr.text("editor-opening"),
            None => SharedString::default(),
        }
    }

    pub(super) fn commit_edit(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.commit_parameters(window, cx)
            && self
                .script_panel
                .update(cx, |panel, cx| panel.commit_metadata_edit(window, cx))
    }

    pub(super) fn save_script(
        &mut self,
        mode: SaveMode,
        after: Option<NextAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_commands_available() || !self.commit_edit(window, cx) {
            return;
        }

        let panel = self.script_panel.read(cx);
        let revision = panel.revision(cx);
        let mut script = mem::take(&mut self.script);
        *script.actions_mut() = panel.snapshot(cx);
        let mut candidates = self.recent.read(cx).paths.clone();
        if let Some(NextAction::Replace(next)) = &after
            && let Some(path) = next.script.path()
        {
            candidates.push(path.to_owned());
        }
        self.pending_save = Some(PendingSave {
            original_path: script.path().map(Path::to_owned),
            progress: None,
            after,
        });
        cx.notify();

        cx.spawn_in(window, async move |editor, cx| -> Result<()> {
            let result = save(&mut script, mode, &editor, cx).await;
            let aliases = if matches!(result, Ok(true)) && mode != SaveMode::CopyAs {
                find_aliases(script.path(), candidates, cx).await
            } else {
                HashSet::new()
            };
            editor.update_in(cx, |editor, window, cx| {
                editor.script = script;
                let pending = editor.pending_save.take().expect("save in progress");
                cx.notify();
                match result {
                    Ok(true) => {
                        if mode != SaveMode::CopyAs {
                            editor.saved_revision = revision;
                            editor.record_current_script(&aliases, cx);
                            editor.update_title(window, cx);
                        }
                        // Edits can have been made while the worker was writing.
                        match pending.after {
                            Some(NextAction::Quit) if editor.confirm_close(window, cx) => cx.quit(),
                            // Save As may have just overwritten the file we loaded.
                            Some(NextAction::Replace(next))
                                if next
                                    .script
                                    .path()
                                    .is_none_or(|path| !aliases.contains(path)) =>
                            {
                                editor.request_replace(*next, window, cx);
                            }
                            _ => {}
                        }
                    }
                    Ok(false) => {}
                    Err(error) => {
                        let tr = cx.global::<Translations>();
                        let detail = match error.downcast_ref::<Error>() {
                            Some(Error::Database(database::Error::DocumentConflict)) => {
                                tr.text("editor-save-conflict")
                            }
                            Some(Error::CopyOverCurrentFile) => {
                                tr.text("editor-save-copy-same-path")
                            }
                            _ => format!("{error:#}").into(),
                        };
                        drop(window.prompt(
                            PromptLevel::Critical,
                            &tr.text("editor-save-failed"),
                            Some(&detail),
                            &[PromptButton::ok(tr.text("common-ok"))],
                            cx,
                        ));
                    }
                }
            })
        })
        .detach_and_log_err(cx);
    }

    /// The caller can close immediately only if no prompt or write is outstanding.
    pub(crate) fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(save) = &mut self.pending_save {
            save.after = Some(NextAction::Quit);
            return false;
        }
        if self.opening || self.unsaved_prompt_open || !self.commit_edit(window, cx) {
            return false;
        }
        if !self.modified(cx) {
            return true;
        }

        self.prompt_unsaved(NextAction::Quit, window, cx);
        false
    }

    pub(super) fn prompt_unsaved(
        &mut self,
        next: NextAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.unsaved_prompt_open = true;
        cx.notify();
        let question = match &next {
            NextAction::Quit => "editor-close-question",
            NextAction::Replace(next) if next.script.path().is_none() => "editor-new-question",
            NextAction::Replace(_) => "editor-open-question",
        };
        let tr = cx.global::<Translations>();
        let answer = window.prompt(
            PromptLevel::Warning,
            &tr.text(question),
            None,
            &[
                PromptButton::ok(tr.text("editor-close-save")),
                PromptButton::new(tr.text("editor-close-discard")),
                PromptButton::cancel(tr.text("common-cancel")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |editor, cx| {
            let answer = answer.await;
            editor.update_in(cx, |editor, window, cx| {
                editor.unsaved_prompt_open = false;
                cx.notify();
                match answer {
                    Ok(0) => editor.save_script(SaveMode::Save, Some(next), window, cx),
                    Ok(1) => match next {
                        NextAction::Quit => cx.quit(),
                        NextAction::Replace(next) => editor.replace_script(*next, window, cx),
                    },
                    _ => {}
                }
            })
        })
        .detach_and_log_err(cx);
    }
}

/// Returns false when the user cancels the save dialog.
async fn save(
    script: &mut Script,
    mode: SaveMode,
    editor: &WeakEntity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<bool> {
    let destination = if mode != SaveMode::Save || script.path().is_none() {
        let Some(destination) = choose_destination(script.path(), mode, cx).await? else {
            return Ok(false);
        };
        Some(destination)
    } else {
        None
    };

    let (progress, mut events) = mpsc::unbounded_channel();
    let write = async move {
        let metadata = spawn_blocking(save_metadata).await?;
        if let Some((path, overwrite)) = destination {
            if mode == SaveMode::CopyAs {
                script
                    .save_copy_as(&path, overwrite, metadata, progress)
                    .await
            } else {
                script.save_as(&path, overwrite, metadata, progress).await
            }
        } else {
            script.save(metadata, progress).await
        }
    };
    let report = async {
        while let Some(progress) = events.recv().await {
            if editor
                .update(cx, |editor, cx| {
                    if let Some(save) = &mut editor.pending_save {
                        save.progress = Some(progress);
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        }
    };
    let (result, ()) = join(Compat::new(write), report).await;
    result?;
    Ok(true)
}

async fn choose_destination(
    current: Option<&Path>,
    mode: SaveMode,
    cx: &mut AsyncWindowContext,
) -> Result<Option<(PathBuf, bool)>> {
    let mut suggested = current.map(Path::to_owned);
    if mode == SaveMode::CopyAs
        && let Some(path) = &mut suggested
    {
        let suffix = cx.update(|_, cx| cx.global::<Translations>().text("editor-copy-suffix"))?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        path.set_file_name(format!("{stem} - {suffix}.actiona"));
    }
    loop {
        let selection = cx.update(|_, cx| {
            let directory = suggested
                .as_deref()
                .and_then(Path::parent)
                .unwrap_or_else(|| Path::new("."));
            let name = suggested.as_deref().and_then(Path::file_name).map_or_else(
                || {
                    format!(
                        "{}.actiona",
                        cx.global::<Translations>().text("editor-untitled")
                    )
                },
                |name| name.to_string_lossy().into_owned(),
            );
            cx.prompt_for_new_path(directory, Some(&name))
        })?;
        let Some(mut path) = selection.await?? else {
            return Ok(None);
        };
        let has_extension = super::open::is_script_path(&path);
        if !has_extension {
            path.as_mut_os_string().push(".actiona");
        }
        let source = current.map(Path::to_owned);
        let (path, exists, same) = cx
            .background_spawn(async move {
                let exists = path.try_exists()?;
                let same = exists
                    && !has_extension
                    && source.is_some_and(|source| {
                        path.is_file() && same_file::is_same_file(source, &path).unwrap_or(false)
                    });
                Ok::<_, io::Error>((path, exists, same))
            })
            .await?;
        if same {
            return Ok(Some((path, false)));
        }
        if !exists || has_extension {
            return Ok(Some((path, exists)));
        }
        // Only the native picker confirms replacement. If adding the suffix
        // changed the target to an existing file, let it confirm that exact name.
        suggested = Some(path);
    }
}

#[cfg(test)]
mod tests {
    use super::{CopyProgress, Translations, copy_status};

    #[test]
    fn copy_status_scales_each_size_in_binary_units() {
        let copy = CopyProgress {
            copied_bytes: 400 * 1024,
            total_bytes: 2 * 1024 * 1024,
        };
        let tr = Translations::load(Some("en-US")).unwrap();
        assert_eq!(copy_status(&tr, &copy), "Copying script… 400 KiB / 2 MiB");
    }
}
