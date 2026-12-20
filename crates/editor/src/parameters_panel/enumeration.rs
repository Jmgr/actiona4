use std::rc::Rc;

use action_definition::parameters::enumeration::EnumParameter;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window,
    component::{
        Sizable as _,
        input::InputGroup,
        searchable_list::SearchableListItem,
        select::{SearchableVec, Select, SelectEvent, SelectState},
    },
    div, px,
};
use serde_json::Value;
use types::platform::Platforms;

use super::{Field, editor::ParameterEditor};
use crate::{platform_badges::PlatformBadges, translations::Translations};

#[derive(Clone)]
struct Variant {
    id: &'static str,
    name: SharedString,
    platforms: Platforms,
}

impl SearchableListItem for Variant {
    type Value = &'static str;
    fn title(&self) -> SharedString {
        self.name.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.id
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        if self.platforms.is_unconstrained() {
            return self.title().into_any_element();
        }
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().min_w_0().truncate().child(self.title()))
            .child(PlatformBadges(self.platforms))
            .into_any_element()
    }
}

pub(super) struct EnumEditor {
    settings: &'static EnumParameter,
    picker: Entity<SelectState<SearchableVec<Variant>>>,
}

impl EnumEditor {
    fn items(settings: &EnumParameter, tr: &Translations) -> SearchableVec<Variant> {
        SearchableVec::new(
            settings
                .variants
                .iter()
                .map(|variant| Variant {
                    id: variant.id,
                    platforms: variant.platforms,
                    name: tr
                        .resolve(variant.name)
                        .map_or_else(|| variant.id.into(), SharedString::from),
                })
                .collect::<Vec<_>>(),
        )
    }

    pub fn new(
        settings: &'static EnumParameter,
        window: &mut Window,
        cx: &mut Context<Field>,
    ) -> Self {
        let items = Self::items(settings, cx.global::<Translations>());
        let picker =
            cx.new(|cx| SelectState::new(items, None, window, cx).searchable(settings.searchable));
        cx.subscribe_in(&picker, window, |field, _, event, window, cx| {
            if let SelectEvent::Confirm(Some(id)) = event {
                field.choose((*id).into(), window, cx);
            }
        })
        .detach();
        Self { settings, picker }
    }
}

impl ParameterEditor for EnumEditor {
    fn refresh(
        &mut self,
        _: Rc<[String]>,
        locale_changed: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if locale_changed {
            let items = Self::items(self.settings, cx.global::<Translations>());
            self.picker
                .update(cx, |state, cx| state.set_items(items, window, cx));
        }
    }

    fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        Some(self.picker.focus_handle(cx))
    }

    fn reset(&mut self, value: Option<&Value>, _: SharedString, window: &mut Window, cx: &mut App) {
        let id = value.and_then(Value::as_str);
        let selected = self
            .settings
            .variants
            .iter()
            .find(|item| Some(item.id) == id);
        self.picker.update(cx, |picker, cx| {
            if let Some(item) = selected {
                picker.set_selected_value(&item.id, window, cx);
            } else {
                picker.set_selected_index(None, window, cx);
            }
            cx.notify();
        });
    }

    fn control(
        &self,
        group: InputGroup,
        field: &Field,
        _: &Window,
        cx: &Context<Field>,
    ) -> InputGroup {
        let has_badges = self
            .settings
            .variants
            .iter()
            .any(|v| !v.platforms.is_unconstrained());
        let select = Select::new(&self.picker)
            .appearance(false)
            .small()
            .placeholder(field.placeholder(cx))
            .accessibility_label(field.name(cx))
            .disabled(field.data.disabled)
            .menu_width(if has_badges { px(300.) } else { px(210.) });
        group.addon(Field::value_addon().child(select))
    }
}
