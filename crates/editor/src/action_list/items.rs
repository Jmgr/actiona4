use std::collections::BTreeMap;

use action_definition::actions::{ACTION_DEFINITIONS, ActionCategory};
use gpui_kit::{SharedString, component::tree};

use crate::translations::Translations;

pub(super) fn action_items(
    filter: Option<&str>,
    translations: &Translations,
    ai_enabled: bool,
) -> Vec<tree::TreeItem> {
    let filter = filter.map(|filter| filter.trim().to_lowercase().replace('_', " "));
    let mut grouped_actions = BTreeMap::<ActionCategory, Vec<tree::TreeItem>>::new();

    for action in ACTION_DEFINITIONS {
        if !ai_enabled && action.category == ActionCategory::Ai {
            continue;
        }
        let label = translations
            .resolve(action.name)
            .map_or_else(|| SharedString::from(action.id), SharedString::from);

        if let Some(filter) = &filter
            && !filter.is_empty()
            && !action.id.to_lowercase().replace('_', " ").contains(filter)
            && !label.to_lowercase().contains(filter)
        {
            continue;
        }

        grouped_actions
            .entry(action.category)
            .or_default()
            .push(tree::TreeItem::new(action.id, label));
    }

    grouped_actions
        .into_iter()
        .map(|(category, actions)| {
            let label = translations
                .resolve(category.name())
                .map_or_else(|| format!("{category:?}").into(), SharedString::from);

            tree::TreeItem::new(category_id(category), label)
                .children(actions)
                .expanded(true)
        })
        .collect()
}

pub(super) fn category_id(category: ActionCategory) -> String {
    (category as u8).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_action_names_case_insensitively() {
        let translations =
            Translations::load(Some("en-US")).expect("load bundled English translations");
        let categories = action_items(Some("  DoUbLe ClIcK "), &translations, true);
        assert_eq!(categories.len(), 1);
        let category = categories.first().unwrap();
        assert_eq!(category.label.as_str(), "Mouse");
        assert!(category.is_expanded());
        assert_eq!(category.children.len(), 1);
        let action = category.children.first().unwrap();
        assert_eq!(action.id.as_str(), "double_click");
        assert_eq!(action.label.as_str(), "Double-click");
    }

    #[test]
    fn filters_french_actions_by_label_and_id() {
        let translations = Translations::load(Some("fr-FR")).expect("load bundled French");
        for filter in ["double click", "double-clic"] {
            let categories = action_items(Some(filter), &translations, true);
            assert_eq!(categories.len(), 1);
            let category = categories.first().unwrap();
            assert_eq!(category.label.as_str(), "Souris");
            assert_eq!(category.children.len(), 1);
            let action = category.children.first().unwrap();
            assert_eq!(action.id.as_str(), "double_click");
            assert_eq!(action.label.as_str(), "Double-clic");
        }
    }

    #[test]
    fn disabled_ai_is_hidden_even_when_searched_by_id() {
        let translations = Translations::load(Some("en-US")).unwrap();
        for id in [
            "generate_text",
            "generate_number",
            "generate_json",
            "generate_image",
        ] {
            assert!(action_items(Some(id), &translations, false).is_empty());
            assert_eq!(action_items(Some(id), &translations, true).len(), 1);
        }
    }

    #[test]
    fn empty_filter_restores_all_actions() {
        let translations =
            Translations::load(Some("en-US")).expect("load bundled English translations");
        let categories = action_items(Some("   "), &translations, true);
        let action_count: usize = categories
            .iter()
            .map(|category| category.children.len())
            .sum();
        assert_eq!(action_count, ACTION_DEFINITIONS.len());
        assert!(action_items(Some("no matching action"), &translations, true).is_empty());
    }
}
