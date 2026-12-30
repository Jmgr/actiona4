use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

use async_compat::Compat;
use file_format::Script;
use gpui_kit::{
    App, AsyncWindowContext, Context, ExternalPaths, PathPromptOptions, PromptButton, PromptLevel,
    Result, TaskExt, Window, component::WindowExt as _,
};

use super::{Editor, recent::find_aliases, save::NextAction};
use crate::translations::Translations;

pub(super) fn is_script_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("actiona"))
}

#[derive(Default)]
pub(super) struct Replacement {
    pub(super) script: Script,
    aliases: HashSet<PathBuf>,
}

impl Editor {
    pub(super) fn on_file_drop(
        &mut self,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let [path] = files.paths()
            && is_script_path(path)
        {
            self.open_script(Some(path.clone()), window, cx);
        }
    }

    pub(super) fn can_replace(&self, window: &mut Window, cx: &mut App) -> bool {
        self.document_idle() && !window.has_active_prompt() && !window.has_active_dialog(cx)
    }

    pub(super) fn open_script(
        &mut self,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_replace(window, cx) {
            return;
        }
        let recent = self.recent.read(cx).paths.clone();
        self.opening = true;
        cx.notify();
        cx.spawn_in(window, async move |editor, cx| {
            let result = load_script(path, recent, cx).await;
            editor.update_in(cx, |editor, window, cx| {
                editor.opening = false;
                cx.notify();
                match result {
                    Ok(Some(next)) => editor.request_replace(next, window, cx),
                    Ok(None) => {}
                    Err(error) => {
                        let tr = cx.global::<Translations>();
                        drop(window.prompt(
                            PromptLevel::Critical,
                            &tr.text("editor-open-failed"),
                            Some(&format!("{error:#}")),
                            &[PromptButton::ok(tr.text("common-ok"))],
                            cx,
                        ));
                    }
                }
            })
        })
        .detach_and_log_err(cx);
    }

    // Check the live document after loading so edits made during I/O are protected too.
    pub(super) fn request_replace(
        &mut self,
        next: Replacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.commit_edit(window, cx) {
            return;
        }
        if self.modified(cx) {
            self.prompt_unsaved(NextAction::Replace(Box::new(next)), window, cx);
        } else {
            self.replace_script(next, window, cx);
        }
    }

    pub(super) fn replace_script(
        &mut self,
        next: Replacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Replacement { script, aliases } = next;
        self.script_panel.update(cx, |panel, cx| {
            panel.replace_tree(script.actions().clone(), window, cx);
        });
        self.saved_revision = self.script_panel.read(cx).revision(cx);
        self.script = script;
        self.document = super::DocumentId::default();
        self.execution = None;
        self.record_current_script(&aliases, cx);
        self.update_title(window, cx);
        cx.notify();
    }
}

async fn load_script(
    path: Option<PathBuf>,
    recent: Vec<PathBuf>,
    cx: &mut AsyncWindowContext,
) -> Result<Option<Replacement>> {
    let path = if let Some(path) = path {
        path
    } else {
        let selection = cx.update(|_, cx| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            })
        })?;
        let Some(mut paths) = selection.await?? else {
            return Ok(None);
        };
        let Some(path) = paths.pop() else {
            return Ok(None);
        };
        path
    };
    if !is_script_path(&path) {
        let message = cx.update(|_, cx| cx.global::<Translations>().text("editor-open-invalid"))?;
        return Err(io::Error::other(message.to_string()).into());
    }
    let script = Compat::new(Script::load(&path, None)).await?;
    let aliases = find_aliases(script.path(), recent, cx).await;
    Ok(Some(Replacement { script, aliases }))
}
