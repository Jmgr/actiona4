use std::{collections::BTreeMap, mem, ops::Range, time::Duration};

use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, Styled as _, Task, UnderlineStyle, Window,
    base::input::{Diagnostic, DiagnosticSeverity, EditorState, InputEvent, RopeExt as _},
    canvas,
    component::ActiveTheme as _,
    point, px,
};
use serde_json::value::RawValue;
use swc_common::{BytePos, Spanned as _};
use swc_ecma_ast::EsVersion;
use swc_ecma_parser::{Parser, StringInput, Syntax, TsSyntax, lexer::Lexer};

use super::{codec::Invalid, editor::LineInput};
use crate::translations::Translations;

#[derive(Clone, Copy)]
pub(super) enum Language {
    Script,
    Schema { native: bool },
}

#[derive(Debug)]
pub(super) struct Issue {
    pub range: Range<usize>,
    pub error: Invalid,
}

impl Issue {
    // Keep the user's caret in place unless the underline would be offscreen.
    pub fn reveal(&self, input: &LineInput, cx: &mut App) {
        let state = input.read(cx);
        if !self.range.is_empty()
            && state
                .range_to_bounds(&self.range)
                .is_some_and(|bounds| bounds.intersect(&state.input_bounds()).size.width <= px(0.))
        {
            input.update(cx, |state, cx| {
                state.set_selected_range(self.range.clone(), cx);
            });
        }
    }
}

impl From<Invalid> for Issue {
    fn from(error: Invalid) -> Self {
        Self { range: 0..0, error }
    }
}

// Single-line inputs expose glyph bounds but only code editors have diagnostic sets.
pub(super) fn underline(input: LineInput, range: Range<usize>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, (), window, cx| {
            let input = input.read(cx);
            if let Some(bounds) = input.range_to_bounds(&range) {
                let visible = bounds.intersect(&input.input_bounds());
                if visible.size.width > px(0.) {
                    window.paint_underline(
                        point(visible.left(), visible.bottom() - px(3.)),
                        visible.size.width,
                        &UnderlineStyle {
                            wavy: true,
                            thickness: px(1.),
                            color: Some(cx.theme().danger),
                        },
                    );
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl Language {
    fn check(self, source: &str) -> Vec<Issue> {
        match self {
            Self::Script => script(source),
            Self::Schema { native } => schema(source, native).into_iter().collect(),
        }
    }

    pub fn watch(self, state: &Entity<EditorState>, window: &mut Window, cx: &mut App) {
        let mut pending = self.schedule(state, window, cx);
        window
            .subscribe(state, cx, move |editor, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    // Dropping the previous task cancels its timer or pending delivery.
                    drop(mem::replace(
                        &mut pending,
                        self.schedule(&editor, window, cx),
                    ));
                }
            })
            .detach();
    }

    fn schedule(self, state: &Entity<EditorState>, window: &Window, cx: &App) -> Task<()> {
        let editor = state.downgrade();
        let snapshot = state.read(cx).text().clone();
        window.spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let source = snapshot.clone();
            let issues = cx
                .background_spawn(async move { self.check(&source.to_string()) })
                .await;
            let _ = editor.update_in(cx, |state, window, cx| {
                if state.text() == &snapshot {
                    publish(state, &issues, cx);
                    window.refresh();
                }
            });
        })
    }

    pub fn check_now(self, editor: &Entity<EditorState>, source: &str, cx: &mut App) -> bool {
        let issues = self.check(source);
        editor.update(cx, |state, cx| {
            publish(state, &issues, cx);
            if let Some(first) = issues.first() {
                state.set_selected_range(first.range.clone(), cx);
            }
        });
        issues.is_empty()
    }
}

fn publish(state: &mut EditorState, issues: &[Issue], cx: &mut Context<EditorState>) {
    let text = state.text().clone();
    let Some(set) = state.diagnostics_mut() else {
        return;
    };
    set.reset(&text);
    for issue in issues {
        let start = text.offset_to_position(issue.range.start);
        let end = text.offset_to_position(issue.range.end);
        set.push(
            Diagnostic::new(start..end, issue.error.message(cx.global::<Translations>()))
                .with_severity(DiagnosticSeverity::Error),
        );
    }
    cx.notify();
}

// Parse the same TypeScript program (including plain JS and top-level await)
// as the runtime. Never transpile or evaluate an editor draft.
fn script(source: &str) -> Vec<Issue> {
    let input = StringInput::new(
        source,
        BytePos(0),
        BytePos(u32::try_from(source.len()).unwrap_or(u32::MAX)),
    );
    let lexer = Lexer::new(
        Syntax::Typescript(TsSyntax::default()),
        EsVersion::Es2020,
        input,
        None,
    );
    let mut parser = Parser::new_from(lexer);
    let fatal = parser.parse_program().err();
    let mut issues: Vec<_> = parser
        .take_errors()
        .into_iter()
        .chain(fatal)
        .map(|error| {
            let span = error.span();
            Issue {
                range: visible_range(source, span.lo.0 as usize..span.hi.0 as usize),
                error: Invalid::Script(detail(error.kind().msg().into_owned())),
            }
        })
        .collect();
    issues.sort_by_key(|issue| issue.range.start);
    issues
}

// Some validators include an entire invalid value in their diagnostic.
fn detail(mut message: String) -> String {
    if message.len() > 300 {
        message.truncate(message.floor_char_boundary(300));
        message.push('…');
    }
    message
}

// Empty spans (especially missing tokens at EOF) need a visible character.
fn visible_range(source: &str, range: Range<usize>) -> Range<usize> {
    let start = source.floor_char_boundary(range.start);
    let end = source.ceil_char_boundary(range.end);
    if source.get(start..end).is_some_and(|s| !s.trim().is_empty()) {
        return start..end;
    }
    let (before, after) = source.split_at(start);
    if let Some(ch) = after.chars().next().filter(|ch| !ch.is_whitespace()) {
        return start..start + ch.len_utf8();
    }
    let end = before.trim_end().len();
    source.floor_char_boundary(end.saturating_sub(1))..end
}

pub(super) fn schema(source: &str, native: bool) -> Option<Issue> {
    if source.trim().is_empty() {
        return None;
    }
    let error = ai::validate_json_schema(source, native).err()?;
    let (range, error) = match error {
        ai::SchemaError::Syntax(error) => {
            let line = error.line();
            let column = error.column();
            let offset = source
                .split_inclusive('\n')
                .take(line.saturating_sub(1))
                .map(str::len)
                .sum::<usize>()
                + column.saturating_sub(1);
            (offset..offset, Invalid::Schema(error.to_string()))
        }
        ai::SchemaError::Invalid { pointer, message } => {
            let range = value_range(source, &pointer).unwrap_or(0..source.len());
            (range, Invalid::Schema(detail(message)))
        }
        ai::SchemaError::NativeSchemaRequired => (
            0..source.len(),
            Invalid::Format("editor-param-schema-object"),
        ),
    };
    Some(Issue {
        range: visible_range(source, range),
        error,
    })
}

// Borrow the exact original slices, preserving escapes, whitespace and duplicate values.
fn value_range(source: &str, pointer: &str) -> Option<Range<usize>> {
    let mut raw = serde_json::from_str::<&RawValue>(source).ok()?;
    for token in pointer.split('/').skip(1) {
        raw = if raw.get().starts_with('[') {
            let items: Vec<&RawValue> = serde_json::from_str(raw.get()).ok()?;
            *items.get(token.parse::<usize>().ok()?)?
        } else {
            let object: BTreeMap<String, &RawValue> = serde_json::from_str(raw.get()).ok()?;
            *object.get(&token.replace("~1", "/").replace("~0", "~"))?
        };
    }
    let start = raw.get().as_ptr().addr() - source.as_ptr().addr();
    Some(start..start + raw.get().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_errors_use_original_byte_ranges() {
        for valid in [
            "vars.value + 1",
            "const value: number = 1;\nawait sleep(value);",
            "let x = '🌸'; x.length",
            "",
        ] {
            assert!(script(valid).is_empty(), "{valid}");
        }
        let source = "const smile = '🌸';\nconst x = ;";
        let issues = script(source);
        assert_eq!(source.get(issues[0].range.clone()), Some(";"));
        let incomplete = "const message =\n";
        let issues = script(incomplete);
        assert_eq!(incomplete.get(issues[0].range.clone()), Some("="));
    }

    #[test]
    fn schema_diagnostics_target_the_invalid_value() {
        let bad_type = r#"{"title":"wrong", "properties":{"café/a~b":{"type":"wrong"}}}"#;
        let issue = schema(bad_type, false).unwrap();
        assert_eq!(
            issue.range.start,
            bad_type.rfind("\"wrong\"").unwrap(),
            "{issue:?}"
        );
        assert_eq!(bad_type.get(issue.range), Some("\"wrong\""));
        let syntax = "{\n  \"🌸\": !\n}";
        assert_eq!(syntax.get(schema(syntax, false).unwrap().range), Some("!"));
        let invalid = r#"{"oneOf":[{"type":"string"},{"type":"bad"}]}"#;
        assert_eq!(
            invalid.get(schema(invalid, false).unwrap().range),
            Some("\"bad\"")
        );
        for target in ["#/$defs/missing", "https://example.invalid/foo"] {
            let reference = format!(r#"{{"properties":{{"price":{{"$ref":"{target}"}}}}}}"#);
            let issue = schema(&reference, false).unwrap();
            assert_eq!(
                reference.get(issue.range.clone()).unwrap(),
                format!(r#""{target}""#),
                "{issue:?}"
            );
        }
        assert!(schema("true", false).is_none());
        assert_eq!(schema("true", true).unwrap().range, 0..4);
    }
}
