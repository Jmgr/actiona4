use std::{borrow::Cow, cell::RefCell, rc::Rc};

use action_definition::{actions::SummaryFormatter, parameters::ParameterSummary as _};
use ai::{
    Connection, ConnectionRef, ConnectionScope, ConnectionSelection, ConnectionStore,
    ConnectionTarget, Provider, UnlockPolicy,
};
use async_compat::Compat;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, ParentElement as _,
    SharedString, Window,
    component::{
        Sizable as _,
        input::InputGroup,
        searchable_list::SearchableListItem,
        select::{SearchableVec, Select, SelectEvent, SelectState},
    },
    px,
};
use serde_json::Value;
use strum::IntoEnumIterator as _;
use tokio_util::sync::CancellationToken;

use super::{Field, editor::ParameterEditor};
use crate::{
    model_picker::Kind,
    settings::{ai as manager, ai_enabled},
    translations::Translations,
};

fn items(
    kind: Kind,
    accounts: &[Connection],
    selection: Option<&ConnectionTarget>,
    tr: &Translations,
) -> Vec<Item> {
    let resolve = |key, args: Option<&fluent::FluentArgs<'_>>| {
        tr.resolve_with_args(key, args).map(Cow::into_owned)
    };
    let format = SummaryFormatter::new(&resolve);
    let mut targets = vec![
        ConnectionTarget::Automatic {
            connection: ConnectionScope::Any,
        },
        ConnectionTarget::Automatic {
            connection: ConnectionScope::Cloud,
        },
        ConnectionTarget::Automatic {
            connection: ConnectionScope::Local,
        },
    ];
    if kind == Kind::Image {
        targets.retain(|t| {
            !matches!(
                t,
                ConnectionTarget::Automatic {
                    connection: ConnectionScope::Local
                }
            )
        });
    }
    targets.extend(
        Provider::iter()
            .filter(|p| kind.supports(*p))
            .map(|provider| {
                ConnectionTarget::Provider(ConnectionRef {
                    provider,
                    selection: ConnectionSelection::Any,
                })
            }),
    );
    targets.extend(accounts.iter().map(named));
    // Preserve unresolved portable references when moving a script.
    if let Some(target) = selection
        && !targets.contains(target)
    {
        targets.push(target.clone());
    }
    targets
        .into_iter()
        .map(|target| Item {
            title: target.parameter_summary(&format).unwrap_or_default().into(),
            value: Some(target),
        })
        .chain([Item {
            title: tr.text("editor-ai-manage"),
            value: None,
        }])
        .collect()
}

fn named(account: &Connection) -> ConnectionTarget {
    ConnectionTarget::Provider(ConnectionRef {
        provider: account.provider,
        selection: ConnectionSelection::Named(account.name.clone()),
    })
}

#[derive(Clone)]
struct Item {
    title: SharedString,
    value: Option<ConnectionTarget>,
}

impl SearchableListItem for Item {
    type Value = Option<ConnectionTarget>;
    fn title(&self) -> SharedString {
        self.title.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.value
    }
}

pub(super) struct ConnectionEditor(Rc<Binding>);

struct Binding {
    kind: Kind,
    picker: Entity<SelectState<SearchableVec<Item>>>,
    accounts: RefCell<Vec<Connection>>,
    loading: RefCell<CancellationToken>,
}

impl ConnectionEditor {
    pub fn new(kind: Kind, window: &mut Window, cx: &mut Context<Field>) -> Self {
        let picker = cx.new(|cx| {
            SelectState::new(SearchableVec::<Item>::new(vec![]), None, window, cx).searchable(true)
        });
        let editor = Rc::new(Binding {
            kind,
            picker,
            accounts: RefCell::default(),
            loading: RefCell::default(),
        });
        let weak = Rc::downgrade(&editor);
        cx.subscribe_in(
            &editor.picker,
            window,
            move |field, _, event, window, cx| {
                if let SelectEvent::Confirm(Some(choice)) = event
                    && ai_enabled(cx)
                    && !field.data.disabled
                {
                    if let Some(target) = choice {
                        field.choose(
                            serde_json::to_value(target).expect("serializable target"),
                            window,
                            cx,
                        );
                    } else if let Some(view) = weak.upgrade() {
                        // This command is never a script value or undo step.
                        view.reset(field.literal.as_ref(), window, cx);
                        window.defer(cx, manager::open);
                    }
                }
            },
        )
        .detach();
        if ai_enabled(cx) {
            let weak = Rc::downgrade(&editor);
            cx.observe_global_in::<manager::ConnectionsChanged>(window, move |_, window, cx| {
                if ai_enabled(cx)
                    && let Some(view) = weak.upgrade()
                {
                    view.reload(window, cx);
                }
            })
            .detach();
            editor.reload(window, cx);
        }
        Self(editor)
    }
}

impl Binding {
    fn reload(self: &Rc<Self>, window: &Window, cx: &Context<Field>) {
        let token = CancellationToken::new();
        self.loading.replace(token.clone()).cancel();
        let weak = Rc::downgrade(self);
        cx.spawn_in(window, async move |field, cx| {
            let Ok(store) = Compat::new(ConnectionStore::open(UnlockPolicy::NonInteractive)).await
            else {
                return;
            };
            if token.is_cancelled() {
                return;
            }
            let Some(view) = weak.upgrade() else { return };
            *view.accounts.borrow_mut() = store
                .list()
                .iter()
                .filter(|c| view.kind.supports(c.provider))
                .cloned()
                .collect();
            let _ = field.update_in(cx, |field, window, cx| {
                view.reset(field.literal.as_ref(), window, cx);
            });
        })
        .detach();
    }
    fn reset(&self, value: Option<&Value>, window: &mut Window, cx: &mut App) {
        let target = value.and_then(|v| serde_json::from_value::<ConnectionTarget>(v.clone()).ok());
        let items = items(
            self.kind,
            &self.accounts.borrow(),
            target.as_ref(),
            cx.global::<Translations>(),
        );
        self.picker.update(cx, |picker, cx| {
            picker.set_items(SearchableVec::new(items), window, cx);
            if let Some(target) = target {
                picker.set_selected_value(&Some(target), window, cx);
            } else {
                picker.set_selected_index(None, window, cx);
            }
        });
    }
}

impl ParameterEditor for ConnectionEditor {
    fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        Some(self.0.picker.focus_handle(cx))
    }

    fn reset(&mut self, value: Option<&Value>, _: SharedString, window: &mut Window, cx: &mut App) {
        self.0.reset(value, window, cx);
    }

    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let tr = cx.global::<Translations>();
        if !ai_enabled(cx) {
            return group.addon(Field::value_addon().child(tr.text("editor-ai-disabled")));
        }
        let select = Select::new(&self.0.picker)
            .appearance(false)
            .small()
            .placeholder(field.placeholder(cx))
            .accessibility_label(field.name(cx))
            .disabled(field.data.disabled)
            .menu_width(px(400.));
        group.addon(Field::value_addon().child(select))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn image_connections_exclude_local_and_discovery_only_providers() {
        let tr = Translations::load(Some("en-US")).unwrap();
        let options = items(Kind::Image, &[], None, &tr);
        let providers = options
            .iter()
            .filter_map(|row| match &row.value {
                Some(ConnectionTarget::Provider(account)) => Some(account.provider),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            providers,
            [Provider::OpenAi, Provider::Gemini, Provider::XAi]
        );
        let local = ConnectionTarget::Automatic {
            connection: ConnectionScope::Local,
        };
        assert!(!options.iter().any(|row| row.value.as_ref() == Some(&local)));
        assert!(
            items(Kind::Image, &[], Some(&local), &tr)
                .iter()
                .any(|row| row.value.as_ref() == Some(&local))
        );
    }

    #[test]
    fn selector_retains_missing_accounts_and_offers_text_providers() {
        let tr = Translations::load(Some("en-US")).unwrap();
        let target = ConnectionTarget::Provider(ConnectionRef {
            provider: Provider::OpenAi,
            selection: ConnectionSelection::Named("Work".into()),
        });
        let choices = items(Kind::Text, &[], Some(&target), &tr);
        assert!(choices.iter().any(|i| i.value.as_ref() == Some(&target)));
        assert!(
            choices
                .iter()
                .any(|i| i.title.contains("OpenAI") && i.title.contains("account"))
        );
        for provider in Provider::iter() {
            let target = ConnectionTarget::Provider(ConnectionRef {
                provider,
                selection: ConnectionSelection::Any,
            });
            assert_eq!(
                choices.iter().any(|i| i.value.as_ref() == Some(&target)),
                provider.supports_text_generation()
            );
        }
        assert!(
            choices
                .iter()
                .any(|i| i.title.contains("Any local connection"))
        );
    }
}
