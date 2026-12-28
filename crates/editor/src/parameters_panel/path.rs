use action_definition::parameters::{ParameterKind, text::PathPicker};
use gpui_kit::{
    Context, ParentElement as _, PathPromptOptions, TaskExt as _, Window,
    component::input::{Input, InputGroup, InputGroupButton},
};
use icons::common::IconType;
use serde_json::Value;

use super::{
    Field,
    codec::Invalid,
    editor::{LineEditor, LineInput},
};
use crate::{action_icons::to_gpui_icon, translations::Translations};

pub(super) struct PathEditor {
    pub input: LineInput,
    pub picker: PathPicker,
}

fn browse(folder: bool, window: &Window, cx: &Context<Field>) {
    let selection = cx.prompt_for_paths(PathPromptOptions {
        files: !folder,
        directories: folder,
        multiple: false,
        prompt: None,
    });
    cx.spawn_in(window, async move |field, cx| {
        let Some(path) = selection.await??.and_then(|mut paths| paths.pop()) else {
            return Ok(());
        };
        field.update_in(cx, |field, window, cx| {
            if !field.scripting
                && !field.data.disabled
                && let Some(path) = path.to_str()
            {
                field.choose(path.into(), window, cx);
            }
        })
    })
    .detach_and_log_err(cx);
}

impl LineEditor for PathEditor {
    fn input(&self) -> &LineInput {
        &self.input
    }

    fn parse(kind: &ParameterKind, input: &str) -> Result<Value, Invalid> {
        kind.validate_text(input)?;
        Ok(input.into())
    }

    fn render_input(
        &self,
        group: InputGroup,
        input: Input,
        field: &Field,
        cx: &Context<Field>,
    ) -> InputGroup {
        let group = group.input(input);
        if field.data.disabled {
            return group;
        }
        let button = |id, icon, key, folder| {
            let label = cx.global::<Translations>().text(key);
            InputGroupButton::new(id)
                .icon(to_gpui_icon(icon))
                .tooltip(label.clone())
                .accessibility_label(label)
                .on_click(cx.listener(move |_, _, window, cx| browse(folder, window, cx)))
        };
        let mut buttons = Field::end_addon("browse").child(button(
            "pick-file",
            IconType::File,
            "editor-param-pick-file",
            false,
        ));
        if matches!(self.picker, PathPicker::FileOrFolder) {
            buttons = buttons.child(button(
                "pick-folder",
                IconType::FolderOpen,
                "editor-param-pick-folder",
                true,
            ));
        }
        group.addon(buttons)
    }
}
