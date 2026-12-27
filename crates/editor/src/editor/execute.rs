use std::{env, mem, path::PathBuf};

use async_compat::Compat;
use execution::{ExecutionManager, InteractiveState, Outcome, Phase};
use futures::executor::block_on;
use gpui_kit::{
    App, Context, InteractiveElement as _, ParentElement as _, SharedString, Styled as _,
    TestSupportExt as _, Window, component::WindowExt as _, div, px,
};

use super::Editor;
use crate::translations::Translations;

fn runner_path() -> color_eyre::Result<PathBuf> {
    Ok(env::current_exe()?
        .with_file_name("actiona-run")
        .with_extension(env::consts::EXE_EXTENSION))
}

impl Editor {
    pub(crate) fn start_interactive(&mut self, window: &Window, cx: &mut Context<Self>) {
        let result = block_on(Compat::new(async {
            self.manager.start_interactive(runner_path()?)
        }));
        let mut state = match result {
            Ok(state) => state,
            Err(error) => {
                self.interactive_error = Some(format!("{error:#}"));
                eprintln!("Failed to start interactive worker ({error:#})");
                cx.notify();
                return;
            }
        };
        cx.spawn_in(window, async move |editor, cx| {
            loop {
                let current = state.borrow_and_update().clone();
                if editor
                    .update_in(cx, |editor, _, cx| {
                        super::picker::set_available(
                            cx.weak_entity(),
                            matches!(current, InteractiveState::Ready { picker: true, .. }),
                            cx,
                        );
                        let error = match current {
                            InteractiveState::Restarting(detail) => {
                                eprintln!("Interactive worker failed ({detail})");
                                Some(detail)
                            }
                            _ => None,
                        };
                        if editor.interactive_error != error {
                            editor.interactive_error = error;
                            cx.notify();
                        }
                    })
                    .is_err()
                    || state.changed().await.is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn document_idle(&self) -> bool {
        self.file_commands_available() && !self.manager.is_active()
    }

    pub(super) fn can_stop(&self) -> bool {
        self.manager.is_active()
            && self.execution.as_ref().is_some_and(|execution| {
                matches!(execution.phase, Phase::Starting | Phase::Running)
            })
    }

    pub(super) fn execute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_replace(window, cx) || !self.commit_edit(window, cx) {
            return;
        }
        let panel = self.script_panel.read(cx);
        let revision = panel.revision(cx);
        let result = (|| -> color_eyre::Result<_> {
            let runner = runner_path()?;
            let snapshot = self.script.execution_snapshot(panel.snapshot(cx))?;
            // Enter the same Tokio runtime as file I/O. start only reserves
            // the slot and spawns the task. No worker I/O runs on the UI thread.
            block_on(Compat::new(async {
                self.manager
                    .start(runner, self.document, revision, snapshot)
            }))
        })();
        let mut state = match result {
            Ok(state) => state,
            Err(error) => {
                Self::show_execution_error(
                    "editor-execution-worker-failed",
                    &format!("{error:#}"),
                    window,
                    cx,
                );
                return;
            }
        };
        self.execution = Some(state.borrow().clone());
        cx.notify();
        cx.spawn_in(window, async move |editor, cx| {
            loop {
                let current = state.borrow_and_update().clone();
                let done = current.phase.is_terminal();
                let result = editor.update_in(cx, |editor, window, cx| {
                    if editor
                        .execution
                        .as_ref()
                        .is_none_or(|active| active.id != current.id)
                    {
                        return;
                    }
                    match &current.phase {
                        Phase::WorkerFailed(detail) => Self::show_execution_error(
                            "editor-execution-worker-failed",
                            detail,
                            window,
                            cx,
                        ),
                        Phase::Finished(Outcome::ScriptFailed(detail)) => {
                            Self::show_execution_error(
                                "editor-execution-failed",
                                detail,
                                window,
                                cx,
                            );
                        }
                        _ => {}
                    }
                    editor.execution = Some(current);
                    cx.notify();
                });
                if result.is_err() || done || state.changed().await.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn show_execution_error(
        title: &'static str,
        detail: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        let detail = SharedString::from(detail.to_owned());
        window.open_alert_dialog(cx, move |alert, _, cx| {
            alert
                .title(cx.global::<Translations>().text(title))
                .centered()
                .width(px(560.))
                .child(
                    div()
                        .id("execution-error-detail")
                        .test_support()
                        .w_full()
                        .whitespace_normal()
                        .child(detail.clone()),
                )
        });
    }

    pub(super) fn stop_execution(&self, cx: &mut Context<Self>) {
        if self.can_stop() {
            self.manager.stop();
            cx.notify();
        }
    }

    pub(crate) fn take_manager(&mut self) -> ExecutionManager {
        self.manager.stop_all();
        mem::take(&mut self.manager)
    }

    pub(super) fn execution_status(&self, cx: &App) -> SharedString {
        let Some(active) = &self.execution else {
            return SharedString::default();
        };
        cx.global::<Translations>().text(match &active.phase {
            Phase::Starting => "editor-execution-starting",
            Phase::Running => "editor-execution-running",
            Phase::Stopping => "editor-execution-stopping",
            Phase::Finished(Outcome::Succeeded) => "editor-execution-completed",
            Phase::Finished(Outcome::Cancelled) => "editor-execution-stopped",
            Phase::Finished(Outcome::ForcedStop) => "editor-execution-forced",
            Phase::Finished(Outcome::ScriptFailed(_)) => "editor-execution-failed",
            Phase::WorkerFailed(_) => "editor-execution-worker-failed",
        })
    }
}
